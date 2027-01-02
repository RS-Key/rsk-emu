// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Public commands share one executable and a private control socket per key.
mod bridge;
mod card_wire;
#[cfg(test)]
mod cli_tests;
mod control;
mod engine;
mod help;
mod host;
mod ipc;
mod library;
mod output;
mod panel;
pub(crate) mod profile;
mod provision;
mod report;
pub(crate) mod requests;
mod state;
mod store;
mod ui;

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EVENT_PAGE_SIZE: usize = 32;

#[derive(Parser)]
#[command(
    name = "rsk-emu",
    version = env!("RSK_RELEASE_VERSION"),
    about = "RS-Key virtual USB authenticator. No arguments opens the desktop.",
    help_template = "{about}

Usage: {usage}

Device management
  start   serve   list   status   stop   gui   attach
  connect   disconnect   restart   bootsel   cycle   cancel-cycle

Library
  create   clone   rename   delete   export   import   profile   snapshot   restore

Input
  prompt   touch   deny   button   panel   wake   press   approve   select   enter-pin
  claim   yield   take-control   resume

Configuration
  build   cache   prepare

Diagnostics
  doctor   capabilities   inspect   events   step   record   stop-recording
  show-report   show-trace   codegen   compare   reproduce   follow

{options}

First session
  rsk-emu doctor                   Check local USB support
  rsk-emu start                    Attach a fresh temporary key
  rsk-emu status                   Check USB and input readiness
  rsk-emu prompt                   Inspect a pending request
  rsk-emu touch                    Confirm a pending request
  rsk-emu stop                     Stop the key

Saved devices
  rsk-emu create personal          Prepare a stopped device
  rsk-emu start personal           Attach the saved device
  rsk-emu stop personal            Release its store
  rsk-emu snapshot create personal baseline
  rsk-emu start --snapshot baseline --name trial

Output
  rsk-emu status --json            Get the full machine-readable record
  rsk-emu list | jq                Pipes and files keep the original output

Use rsk-emu <command> --help for options or rsk-emu raw --help for protocol testing."
)]
struct Cli {
    /// Print records as JSON in the terminal.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    #[command(flatten)]
    Library(library::Operation),
    /// Open the desktop. Use gui NAME to select a saved key.
    Gui(NewKey),
    /// Open an existing key in the desktop.
    Attach(Target),
    /// Start a background key. Use start NAME for a saved device.
    #[command(
        after_help = "Examples\n  rsk-emu start personal\n  rsk-emu start --snapshot registered --name trial\n  rsk-emu start --name demo --profile key.toml\n  rsk-emu start --backend picoem --export-only\n  rsk-emu start --usbredir key.sock"
    )]
    Start(NewKey),
    /// Keep a key in the foreground. Stop it from a second terminal.
    #[command(
        after_help = "Example\n  rsk-emu serve --name demo --export-only\n  rsk-emu stop demo"
    )]
    Serve(NewKey),
    #[cfg(target_os = "macos")]
    #[command(hide = true, name = "__mac-import")]
    MacImport { port: u16 },
    /// List running instances and saved devices in the selected library.
    List,
    /// Check run readiness or the build toolchain without fetching or installing anything.
    Doctor {
        /// Import and remove a temporary factory key. No saved state is used.
        #[arg(long, conflicts_with_all=["build","source","device","snapshot","supervised","control","name","profile","store","restore","board","features","revision","build_id","cache","image","auto","free_button","export_only","usbredir","record"])]
        usb: bool,
        /// Check build tools and dependencies instead of device startup.
        #[arg(long)]
        build: bool,
        /// Check a local firmware checkout.
        #[arg(long, requires = "build")]
        source: Option<PathBuf>,
        #[command(flatten)]
        key: NewKey,
    },
    /// List, inspect or remove cached device builds.
    #[command(
        after_help = "Examples\n  rsk-emu cache list\n  rsk-emu cache info BUILD_ID\n  rsk-emu cache clean\n  rsk-emu cache clean BUILD_ID --apply"
    )]
    Cache(CacheArgs),
    /// Build a trusted device variant, or report the stock build.
    #[command(
        after_help = "Examples\n  rsk-emu build --backend both --features strict-up --offline\n  rsk-emu build --source ./RS-Key --profile key.toml\n  rsk-emu build --revision dev\nCargo may execute build scripts. Only use sources you trust."
    )]
    Build {
        /// Copy inputs from this trusted checkout, including local edits.
        #[arg(long, conflicts_with = "build_id")]
        source: Option<PathBuf>,
        #[command(flatten)]
        key: NewKey,
    },
    /// Create a prepared snapshot.
    Prepare {
        destination: PathBuf,
        #[command(flatten)]
        key: NewKey,
    },
    /// Save, inspect or manage snapshots.
    #[command(
        after_help = "Examples\n  rsk-emu snapshot list\n  rsk-emu snapshot create DEVICE NAME\n  rsk-emu snapshot show NAME\n  rsk-emu snapshot describe NAME TEXT\n  rsk-emu snapshot rename FROM TO\n  rsk-emu snapshot delete NAME --yes\n  rsk-emu snapshot DEST --store PATH"
    )]
    Snapshot(library::SnapArgs),
    /// Summarize a session directory, report.json or trace.zip.
    ShowReport { path: PathBuf },
    /// Print a saved event timeline.
    ShowTrace { path: PathBuf },
    /// Generate source code for recorded actions. Output is always plain text.
    Codegen {
        path: PathBuf,
        #[arg(long, value_enum, default_value = "cli")]
        language: report::Language,
    },
    /// Compare device observations from two recordings.
    Compare { original: PathBuf, repeat: PathBuf },
    /// Start a separate key with the recorded backend. Input is never replayed.
    Reproduce {
        path: PathBuf,
        /// Validate inputs and show the plan without starting a device.
        #[arg(long)]
        check_only: bool,
        #[command(flatten)]
        key: NewKey,
    },
    /// Guide a reproduction from the first device event. Never send input.
    Follow {
        path: PathBuf,
        #[command(flatten)]
        target: Target,
        /// Seconds to wait for each matching device observation.
        #[arg(long,default_value="90",value_parser=clap::value_parser!(u64).range(1..=3600))]
        timeout: u64,
    },
    #[command(flatten)]
    Device(DeviceCmd),
}

#[derive(Subcommand)]
enum DeviceCmd {
    /// Check connection, board and input state. Use --json for all identifiers.
    Status(Action),
    /// List the operations available on the current key.
    Capabilities(Action),
    /// Read the current state and recent events.
    Inspect(Action),
    /// Stop the owner and finalize its recordings.
    Stop(Action),
    /// Import the existing USB export on this host.
    Connect(Action),
    /// Unplug the device and keep its state.
    Disconnect(Action),
    /// Power cycle the key and reconnect it.
    Restart(Action),
    /// Reboot a Picoem key into the RP2350 USB bootloader for picotool.
    Bootsel(Action),
    /// Confirm the pending presence request.
    Touch(Action),
    /// Decline the current request.
    Deny(Action),
    /// Reserve the input controls for one client.
    Claim(Action),
    /// Release the input lease.
    Yield(Action),
    /// Read the current prompt without answering it.
    Prompt(Action),
    /// Read events following the specified sequence number.
    Events(Action),
    /// Mark an application step on the device timeline.
    Step(Action),
    /// Send a physical button gesture.
    Button(Action),
    /// Read display and touch readiness.
    Panel(Action),
    /// Wake the display.
    Wake(Action),
    /// Press a display location.
    Press(Action),
    /// Approve a confirmation on the display.
    Approve(Action),
    /// Choose an option on the display.
    Select(Action),
    /// Enter a PIN from a private file for the pending prompt.
    EnterPin(Action),
    /// Cycle the USB connection without changing persistent state.
    Cycle(Action),
    /// Cancel the current reconnect series after this iteration.
    CancelCycle(Action),
    /// Start a new recording under the specified directory.
    Record(Action),
    /// Finalize the current recording without stopping the device.
    StopRecording(Action),
    /// Reset a disposable key, or restore DEVICE --snapshot NAME --yes while stopped.
    Restore(Action),
    /// Revoke an active controller and cancel held input.
    TakeControl(Action),
    /// Continue a paused SDK scenario after inspection.
    Resume(Action),
}

#[derive(Clone, Args, Default)]
struct Target {
    /// Select a key by name.
    #[arg(long, conflicts_with = "control")]
    name: Option<String>,
    /// Use a private endpoint instead of a key name.
    #[arg(long)]
    control: Option<PathBuf>,
}
#[derive(ValueEnum, Clone, Copy, PartialEq, Eq, Default)]
enum Backend {
    #[default]
    Native,
    Picoem,
    Both,
}
impl Backend {
    fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Picoem => "picoem",
            Self::Both => "both",
        }
    }
}

#[derive(ValueEnum, Clone, Copy, PartialEq, Eq)]
enum CacheOp {
    List,
    Info,
    Clean,
}
#[derive(Args)]
struct CacheArgs {
    /// List entries, inspect a build or preview cleanup.
    operation: CacheOp,
    /// Limit the operation to one build ID. Required for info.
    id: Option<String>,
    /// Use this build cache directory.
    #[arg(long)]
    cache: Option<PathBuf>,
    /// Actually remove unused entries. Clean defaults to a preview.
    #[arg(long)]
    apply: bool,
}
#[derive(Args, Clone)]
struct NewKey {
    /// Start an existing library key.
    #[arg(long, conflicts_with = "snapshot")]
    device: Option<String>,
    /// Use a disposable copy of a named snapshot.
    #[arg(long)]
    snapshot: Option<String>,
    #[arg(long, hide = true)]
    supervised: bool,
    #[command(flatten)]
    target: Target,
    #[arg(long, value_enum, default_value = "native")]
    backend: Backend,
    /// TOML file or saved profile @NAME.
    #[arg(long, conflicts_with_all=["restore","board"])]
    profile: Option<PathBuf>,
    /// Read provisioning values from a private file.
    #[arg(long, requires = "profile")]
    secrets: Option<PathBuf>,
    /// Keep state in this directory across runs.
    #[arg(long)]
    store: Option<PathBuf>,
    /// Start with a copy of a snapshot directory.
    #[arg(long, conflicts_with = "board")]
    restore: Option<PathBuf>,
    /// Choose a button or touchscreen board.
    #[arg(long, value_parser=["default","display"])]
    board: Option<String>,
    /// Enable a comma-separated list of firmware features.
    #[arg(long)]
    features: Option<String>,
    /// Tag, branch or commit. Only build can fetch.
    #[arg(long, conflicts_with = "image")]
    revision: Option<String>,
    /// Reuse a build by its exact ID.
    #[arg(long, conflicts_with = "image")]
    build_id: Option<String>,
    /// Private cache of custom device builds.
    #[arg(long)]
    cache: Option<PathBuf>,
    /// Use local sources and the Cargo cache only.
    #[arg(long)]
    offline: bool,
    /// Use a combined firmware ELF with Picoem.
    #[arg(long)]
    image: Option<PathBuf>,
    /// Auto-confirm user presence (manual by default).
    #[arg(long, conflicts_with = "free_button")]
    auto: bool,
    /// Delay automatic input in milliseconds.
    #[arg(long, requires = "auto", default_value = "0")]
    auto_touch_ms: u32,
    /// Allow physical BOOT gestures on manual button keys.
    #[arg(long)]
    free_button: bool,
    /// Wait for a local PC/SC reader before reporting readiness.
    #[arg(long)]
    wait_pcsc: bool,
    /// Use non-interactive sudo for USB/IP on Linux.
    #[arg(long, conflicts_with_all=["export_only","usbredir"])]
    sudo_usbip: bool,
    /// Export USB/IP locally without attaching.
    #[arg(long,conflicts_with_all=["usbredir","wait_pcsc"])]
    export_only: bool,
    /// Serve a QEMU USB redirection socket.
    #[arg(long, conflicts_with = "wait_pcsc")]
    usbredir: Option<PathBuf>,
    /// Startup seconds (native 90, picoem 420).
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=3600))]
    timeout: Option<u64>,
    /// Start a new recording in this directory.
    #[arg(long)]
    record: Option<PathBuf>,
}
#[derive(Args, Default)]
struct Action {
    #[arg(long)]
    snapshot: Option<String>,
    #[arg(long)]
    yes: bool,
    #[command(flatten)]
    target: Target,
    value: Option<String>,
    #[arg(long)]
    request: Option<String>,
    #[arg(long)]
    session: Option<String>,
    #[arg(long)]
    lease: Option<String>,
    #[arg(long)]
    after: Option<u64>,
    #[arg(long)]
    timeout: Option<u64>,
    #[arg(long)]
    count: Option<u32>,
    #[arg(long)]
    interval: Option<u32>,
    #[arg(long)]
    duration: Option<u32>,
    #[arg(long)]
    x: Option<u32>,
    #[arg(long)]
    y: Option<u32>,
    #[arg(long)]
    pin_file: Option<PathBuf>,
}
impl DeviceCmd {
    fn parts(self) -> (&'static str, Action) {
        use DeviceCmd::*;
        match self {
            TakeControl(v) => ("take-control", v),
            Resume(v) => ("resume", v),
            Status(v) => ("status", v),
            Inspect(v) => ("inspect", v),
            Capabilities(v) => ("capabilities", v),
            Stop(v) => ("stop", v),
            Connect(v) => ("connect", v),
            Disconnect(v) => ("disconnect", v),
            Restart(v) => ("power-cycle", v),
            Bootsel(v) => ("bootsel", v),
            Touch(v) => ("touch", v),
            Deny(v) => ("deny", v),
            Claim(v) => ("claim", v),
            Yield(v) => ("yield", v),
            Prompt(v) => ("prompt", v),
            Events(v) => ("events", v),
            Step(v) => ("step", v),
            Button(v) => ("button", v),
            Panel(v) => ("panel", v),
            Wake(v) => ("wake", v),
            Press(v) => ("press", v),
            Approve(v) => ("approve", v),
            Select(v) => ("select", v),
            EnterPin(v) => ("enter-pin", v),
            Cycle(v) => ("cycle", v),
            CancelCycle(v) => ("cancel-cycle", v),
            Record(v) => ("record", v),
            StopRecording(v) => ("stop-recording", v),
            Restore(v) => ("restore", v),
        }
    }
}

fn id() -> Result<String> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| anyhow::anyhow!("system RNG unavailable"))?;
    Ok(format!("{:032x}", u128::from_le_bytes(random)))
}
fn directory() -> PathBuf {
    scoped_directory(runtime_directory())
}

fn scoped_directory(base: PathBuf) -> PathBuf {
    if let Some(home) = std::env::var_os("RSK_EMU_HOME").filter(|h| !h.is_empty()) {
        use sha2::{Digest, Sha256};
        let path = std::path::absolute(&home).unwrap_or_else(|_| home.into());
        let hash = format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()));
        return base.join(&hash[..16]);
    }
    base
}
fn runtime_directory() -> PathBuf {
    #[cfg(unix)]
    return std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
        .join(format!("rsk-emu-{}", rustix::process::getuid().as_raw()));
    #[cfg(windows)]
    // An elevated install may have left an administrator-only directory
    // under TEMP. Keep discovery in the user's local application data.
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("rsk-emu-runtime")
}

fn endpoints() -> Result<Vec<PathBuf>> {
    if !directory().exists() {
        return Ok(vec![]);
    }
    store::private(&directory())?;
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory())? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "sock") && !ipc::abandoned(&path) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}
fn named_path(name: &str) -> PathBuf {
    directory().join(format!("{}.sock", name.to_ascii_lowercase()))
}

#[derive(Debug)]
struct KeyCount(usize);
impl std::fmt::Display for KeyCount {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("expected one key, choose --name or --control")
    }
}
impl std::error::Error for KeyCount {}

impl Target {
    fn path(&self, creating: bool) -> Result<PathBuf> {
        if let Some(path) = &self.control {
            return Ok(std::path::absolute(path)?);
        }
        if self.name.is_none() && !creating {
            let paths = endpoints()?;
            ensure!(paths.len() == 1, KeyCount(paths.len()));
            return Ok(paths[0].clone());
        }
        let mut name = self.name.as_deref().unwrap_or("default");
        let entry;
        if !creating && library::object_id(name) {
            entry = library::Catalog::open()?.find(library::Kind::Device, name)?;
            name = entry.name();
        }
        ensure!(library::valid(name), "invalid key name");
        Ok(named_path(name))
    }
}

impl NewKey {
    fn timeout_seconds(&self) -> u64 {
        // Preparing a PIN on an emulated display can take several firmware boots.
        self.timeout.unwrap_or(match self.backend {
            Backend::Native => 90,
            Backend::Picoem | Backend::Both => 420,
        })
    }
}

fn start(key: &NewKey) -> Result<Value> {
    let mut launch = key.clone();
    if let Some(which) = key.device.as_deref().or(key.snapshot.as_deref()) {
        let kind = if key.device.is_some() {
            library::Kind::Device
        } else {
            library::Kind::Snapshot
        };
        let e = library::Catalog::open()?.find(kind, which)?;
        launch.backend = if e.info["backend"] == "picoem" {
            Backend::Picoem
        } else {
            Backend::Native
        };
        let exact = e.info["id"].as_str().map(str::to_owned);
        if key.device.is_some() {
            launch.device = exact
        } else {
            launch.snapshot = exact
        }
    }
    spawn_owner(&launch, None)
}

fn spawn_owner(key: &NewKey, source: Option<&str>) -> Result<Value> {
    let timeout = key.timeout_seconds();
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_remove("RSK_EMU_SOURCE_SESSION");
    if let Some(source) = source {
        cmd.env("RSK_EMU_SOURCE_SESSION", source);
    }
    cmd.args([
        "serve",
        "--backend",
        key.backend.name(),
        "--timeout",
        &timeout.to_string(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped());
    for (flag, value) in [
        ("--control", &key.target.control),
        ("--profile", &key.profile),
        ("--secrets", &key.secrets),
        ("--store", &key.store),
        ("--cache", &key.cache),
        ("--restore", &key.restore),
        ("--image", &key.image),
        ("--record", &key.record),
        ("--usbredir", &key.usbredir),
    ] {
        if let Some(value) = value {
            cmd.arg(flag).arg(value);
        }
    }
    for (flag, value) in [
        ("--device", &key.device),
        ("--snapshot", &key.snapshot),
        ("--revision", &key.revision),
        ("--build-id", &key.build_id),
        ("--name", &key.target.name),
        ("--board", &key.board),
        ("--features", &key.features),
    ] {
        if let Some(value) = value {
            cmd.arg(flag).arg(value);
        }
    }
    if key.auto && key.auto_touch_ms > 0 {
        cmd.arg("--auto-touch-ms")
            .arg(key.auto_touch_ms.to_string());
    }
    for (flag, yes) in [
        ("--supervised", key.supervised),
        ("--auto", key.auto),
        ("--offline", key.offline),
        ("--free-button", key.free_button),
        ("--wait-pcsc", key.wait_pcsc),
        ("--sudo-usbip", key.sudo_usbip),
        ("--export-only", key.export_only),
    ] {
        if yes {
            cmd.arg(flag);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0200;
        cmd.creation_flags(crate::child::CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let log = tempfile::tempfile()?;
    let mut child = cmd.stderr(log.try_clone()?).spawn()?;
    let output = child.stdout.take().context("missing readiness channel")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(output).read_line(&mut line);
        let _ = tx.send(line);
    });
    let result = rx.recv_timeout(Duration::from_secs(timeout + 5));
    if let Ok(line) = &result
        && let Ok(row) = serde_json::from_str::<Value>(line)
        && row["session"].is_string()
    {
        return Ok(row);
    }
    let _ = child.kill();
    child.wait()?;
    use std::io::{Read, Seek};
    let mut log = log;
    log.rewind()?;
    let mut detail = String::new();
    log.take(2048).read_to_string(&mut detail)?;
    if result.is_err() {
        bail!("key startup timed out")
    }
    bail!("owner exited during startup: {}", detail.trim())
}

fn action(op: &str, mut a: Action) -> Result<Value> {
    if !matches!(op, "button" | "select" | "record")
        && let Some(n) = a.value.take()
    {
        ensure!(
            a.target.name.is_none() && a.target.control.is_none(),
            "select one key"
        );
        a.target.name = Some(n);
    }
    if let Some(s) = a.snapshot {
        ensure!(
            op == "restore" && a.yes && a.target.control.is_none(),
            "confirm with restore DEVICE --snapshot NAME --yes"
        );
        return library::Catalog::open()?
            .restore(a.target.name.as_deref().context("missing device")?, &s);
    }
    let path = a.target.path(false)?;
    ensure!(
        a.value.is_some() == matches!(op, "button" | "select" | "record"),
        "check positional arguments for {op}"
    );
    let mut q = json!({"action":op,"session":a.session,"request":a.request,"lease":a.lease,
        "duration":a.duration,"interval":a.interval,"x":a.x,"y":a.y,"count":a.count});
    if matches!(
        op,
        "events"
            | "take-control"
            | "resume"
            | "step"
            | "button"
            | "stop"
            | "cycle"
            | "cancel-cycle"
            | "record"
            | "stop-recording"
            | "restore"
            | "connect"
            | "disconnect"
            | "power-cycle"
            | "bootsel"
    ) {
        let status = ipc::request(&path, json!({"action":"status"}))?;
        if a.session.is_none() {
            q["session"] = status["session"].clone();
        }
        if op == "take-control" {
            q["control_epoch"] = status["control_epoch"].clone();
        } else if op == "resume" {
            q["pause_id"] = status["pause_id"].clone();
        }
        if op != "events" {
            q["attachment"] = status["attachment"].clone();
        }
    }
    if op == "events" {
        q["after"] = json!(a.after.unwrap_or_default());
        q["timeout"] = json!(a.timeout.unwrap_or_default());
    }
    if op == "record" {
        q["directory"] = json!(std::path::absolute(
            a.value.as_deref().context("missing path")?
        )?);
    }
    if op == "cycle" {
        q["timeout"] = json!(a.timeout.unwrap_or(3600));
    }
    if op == "button" {
        q["gesture"] = json!(a.value);
    }
    if op == "select" {
        q["choice"] = json!(a.value);
    }
    if op == "enter-pin" {
        let pin = a.pin_file.context("use --pin-file")?;
        store::secret_file(&pin)?;
        q["pin"] = json!(std::fs::read_to_string(pin)?.trim_end());
    }
    if matches!(op, "touch" | "deny" | "approve" | "enter-pin" | "select") && a.request.is_none() {
        q["request"] = ipc::request(&path, json!({"action":"prompt"}))?["request"].clone();
        ensure!(q["request"].is_string(), "no active request");
    }
    if let Some(o) = q.as_object_mut() {
        o.retain(|_, v| !v.is_null());
    }
    if op == "inspect" {
        let mut row = ipc::request(&path, json!({"action":"status"}))?;
        let cursor = row["seq"]
            .as_u64()
            .unwrap_or_default()
            .saturating_sub(EVENT_PAGE_SIZE as u64);
        row["events"] = ipc::request(
            &path,
            json!({"action":"events","session":row["session"],"after":cursor}),
        )?;
        row["prompt"] = ipc::request(&path, json!({"action":"prompt","session":row["session"]}))?;
        return Ok(row);
    }
    let result = ipc::request(&path, q)?;
    if op == "stop" {
        wait_for_stop(&path)?;
    }
    Ok(result)
}

fn wait_for_stop(path: &Path) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(30);
    while path.try_exists()? {
        ensure!(Instant::now() < until, "key did not stop");
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

pub fn launch() -> Result<()> {
    if let Some(flag) = std::env::args().nth(1)
        && flag.starts_with('-')
        && !matches!(
            flag.as_str(),
            "-h" | "--help" | "-V" | "--version" | "--json"
        )
    {
        bail!("choose a command first. Use rsk-emu start --help or rsk-emu raw --help");
    }
    let cli = help::parse();
    ensure!(
        cli.cmd.is_some() || !cli.json,
        "choose a command with --json"
    );
    let output = output::Output::new(&cli);
    output.progress();
    dispatch(cli, &output).map_err(|error| output.error(error))
}

fn dispatch(cli: Cli, output: &output::Output) -> Result<()> {
    if matches!(
        &cli.cmd,
        None | Some(Cmd::Gui(_) | Cmd::Attach(_) | Cmd::Serve(_))
    ) && let Err(error) = store::disposable::cleanup()
    {
        eprintln!("rsk-emu: could not clean up temporary keys: {error:#}");
    }
    let result = match cli.cmd {
        None => return ui::open(None, None),
        Some(Cmd::Gui(mut key)) => {
            if let Some(name) = key.device.as_deref() {
                let entry = library::Catalog::open()?.find(library::Kind::Device, name)?;
                let path = named_path(entry.name());
                if path.exists() && !ipc::abandoned(&path) {
                    let row = ipc::request(&path, json!({"action":"status"}))?;
                    ensure!(
                        row["device_id"] == entry.info["id"],
                        "stale: instance changed"
                    );
                    return ui::open(None, Some(path));
                }
                key.device = entry.info["id"].as_str().map(str::to_owned);
            }
            return ui::open(Some(key), None);
        }
        Some(Cmd::Attach(target)) => {
            let path = target.path(false)?;
            ipc::request(&path, json!({"action":"status"}))?;
            return ui::open(None, Some(path));
        }
        Some(Cmd::List) => library::commands::devices()?,
        Some(Cmd::Library(op)) => op.execute()?,
        Some(Cmd::Doctor {
            usb,
            mut key,
            build,
            source,
        }) => {
            if usb {
                ensure!(
                    key.backend != Backend::Both,
                    "choose one backend for the USB check"
                );
                let row = host::probe::check(&key, control::stop_flag()?.as_ref());
                if cli.json || output.human() {
                    output.print(&row);
                } else {
                    println!("USB client available: {}", row["host"]);
                    println!(
                        "{}",
                        row["connection"]["detail"].as_str().unwrap_or_default()
                    );
                }
                ensure!(row["ok"] == true, "USB connection check failed");
                return Ok(());
            }
            let legacy = std::env::args_os().len() == 2;
            if !std::env::args_os()
                .any(|a| a == "--backend" || a.to_string_lossy().starts_with("--backend="))
            {
                key.backend = Backend::Both
            }
            let (row, ok) = profile::doctor::check(&key, source.as_deref(), build);
            if legacy || cli.json || output.human() {
                output.print(&row)
            } else {
                profile::doctor::show(&row)
            }
            if !legacy && !ok {
                bail!("requested prerequisites unavailable")
            }
            return Ok(());
        }
        Some(Cmd::Cache(args)) => profile::cache::manage(args)?,
        Some(Cmd::Build { key, source }) => {
            let stopping = control::stop_flag()?;
            let (rows, ok) = profile::build(&key, source.as_deref(), &stopping)?;
            if !ok {
                output.print(&rows);
                bail!("one or more device builds failed")
            }
            rows
        }
        Some(Cmd::Snapshot(args)) => library::snapshots(args)?,
        Some(Cmd::Prepare { key, destination }) => control::prepare(key, &destination)?,
        Some(Cmd::Start(key)) => start(&key)?,
        Some(Cmd::Serve(key)) => return control::serve(key, output),
        #[cfg(target_os = "macos")]
        Some(Cmd::MacImport { port }) => return host::guard_import(port),
        Some(Cmd::Device(cmd)) => {
            let (op, a) = cmd.parts();
            action(op, a)?
        }
        Some(Cmd::ShowReport { path }) => report::show(&path, false)?,
        Some(Cmd::ShowTrace { path }) => report::show(&path, true)?,
        Some(Cmd::Codegen { path, language }) => return report::codegen(&path, language),
        Some(Cmd::Compare { original, repeat }) => report::compare(&original, &repeat)?,
        Some(Cmd::Reproduce {
            path,
            key,
            check_only,
        }) => report::reproduce(&path, key, check_only)?,
        Some(Cmd::Follow {
            path,
            target,
            timeout,
        }) => report::follow(&path, &target.path(false)?, timeout, output)?,
    };
    if result["shared_identity"] == true {
        eprintln!(
            "Copies share USB identity and credentials. Use separate hosts or attach only one copy at a time."
        );
    }
    if result["private"] == true {
        eprintln!(
            "Private device archive contains credentials. Do not attach it to a test report."
        );
    }
    output.print(&result);
    Ok(())
}
