// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

pub(super) mod cache;
mod compiler;
pub(super) mod doctor;
pub(super) mod history;
mod previous;
mod source;
use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const DISPLAY: &str = "waveshare-rp2350-touch-lcd-2.8";
pub(super) const DISPLAY_V2: &str = "waveshare-rp2350-touch-lcd-2.8-v2";
pub(super) const BOOTSEL_IDS: (u16, u16) = (0x2e8a, 0x000f);
// The launcher and the board both need these images. Keep one copy of each.
pub static ELF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/RSK_EMU_ELF"));
pub static SCREEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/RSK_EMU_DISPLAY_ELF"));
pub const ROM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/RSK_EMU_ROM"));

pub fn bundled_image(display: bool) -> &'static [u8] {
    if display { SCREEN } else { ELF }
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    revision: Option<String>,
    board: Option<String>,
    features: Option<Vec<String>>,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    chip_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u32,
    #[serde(default)]
    build: Selection,
    #[serde(default)]
    identity: Identity,
    #[serde(default)]
    usb: Usb,
    device: Option<Value>,
    fido: Option<Value>,
    piv: Option<Value>,
    openpgp: Option<Value>,
    oath: Option<Value>,
    presence: Option<Presence>,
    led: Option<Value>,
    otp: Option<Value>,
    management: Option<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Presence {
    timeout: u8,
}

use crate::native_info::compiled_features;
pub use crate::usb_profile::Usb;
impl Usb {
    fn phy(&self, presence: Option<Presence>) -> Result<rsk_phy::PhyData> {
        use rsk_phy::{USB_ITF_CCID, USB_ITF_HID, USB_ITF_KB};
        let mask = self.interfaces.as_ref().map(|_| {
            (u8::from(self.has("ccid")) * USB_ITF_CCID)
                | (u8::from(self.has("fido")) * USB_ITF_HID)
                | (u8::from(self.has("otp")) * USB_ITF_KB)
        });
        let name = |s: &String| rsk_phy::Product::new(s.as_bytes()).context("invalid USB string");
        let timeout = presence.map(|p| p.timeout);
        ensure!(
            timeout.is_none_or(|t| t >= rsk_device::presence::MIN_TIMEOUT_SECS),
            "presence.timeout must be 10 to 255 seconds"
        );
        Ok(rsk_phy::PhyData {
            vid_pid: (self.vidpid.is_some() || self.vid.is_some()).then(|| self.ids()),
            usb_product: self.product.as_ref().map(name).transpose()?,
            usb_manufacturer: self.manufacturer.as_ref().map(name).transpose()?,
            enabled_usb_itf: mask,
            presence_timeout: timeout,
            ..Default::default()
        })
    }
}
pub struct Build {
    pub(super) origin: Option<history::Origin>,
    pub executable: PathBuf,
    pub metadata: Value,
    pub usb: Usb,
    pub identity: Option<String>,
    pub display: bool,
    pub settings: Value,
    pub phy: rsk_phy::PhyData,
    pub image: Option<PathBuf>,
    _temp: Option<tempfile::NamedTempFile>,
    _lease: Option<fs::File>,
}
pub fn digest(path: impl AsRef<Path>) -> Result<String> {
    let mut sha = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}

fn parse<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    toml::from_str(s).map_err(|_| anyhow::anyhow!("invalid profile TOML, field or type"))
}
fn validate_device(p: &Profile, settings: &Value) -> Result<()> {
    if let Some(id) = &p.identity.chip_id {
        ensure!(
            id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()),
            "expected 16 hex digits for identity.chip_id"
        );
    }
    p.usb.validate()?;
    ensure!(
        p.usb.has("fido") || settings.get("fido").is_none(),
        "FIDO provisioning needs FIDO HID"
    );
    ensure!(
        p.usb.has("ccid")
            || ["piv", "openpgp", "oath", "led", "otp", "management"]
                .iter()
                .all(|k| settings.get(k).is_none()),
        "card provisioning needs CCID"
    );
    ensure!(
        p.usb.has("otp") || settings.get("otp").is_none(),
        "HOTP slots require OTP HID"
    );
    if let Some(enabled) = settings["management"]["enabled"].as_array() {
        for app in ["fido", "openpgp", "otp", "oath", "piv"] {
            ensure!(
                settings.get(app).is_none() || enabled.iter().any(|name| name == app),
                "management.enabled excludes configured {app}"
            );
        }
    }
    if let Some(board) = &p.build.board {
        ensure!(
            matches!(board.as_str(), "default" | DISPLAY | DISPLAY_V2),
            "unknown board"
        );
    }
    Ok(())
}
fn validate_document(mut p: Profile) -> Result<()> {
    ensure!(p.version == 1, "unsupported profile version");
    if let Some(rev) = &p.build.revision {
        source::validate(rev)?;
    }
    if p.build.revision.is_none()
        && let Some(features) = &p.build.features
    {
        cache::effective(features)?;
    }
    let configured = settings(&mut p, None, true)?;
    validate_device(&p, &configured)?;
    p.usb.phy(p.presence)?;
    Ok(())
}

pub(super) fn document(text: &str) -> Result<Value> {
    validate_document(parse(text)?)?;
    let data: Value = parse(text)?;
    for app in [
        "device",
        "fido",
        "piv",
        "openpgp",
        "oath",
        "led",
        "otp",
        "management",
    ] {
        ensure!(
            data.get(app).is_none_or(Value::is_object),
            "invalid {app} fields"
        );
    }
    Ok(data)
}
pub(super) const APPLICATIONS: [(&str, u16); 6] = [
    ("fido", rsk_devconf::CAP_FIDO2),
    ("u2f", rsk_devconf::CAP_U2F),
    ("piv", rsk_devconf::CAP_PIV),
    ("openpgp", rsk_devconf::CAP_OPENPGP),
    ("otp", rsk_devconf::CAP_OTP),
    ("oath", rsk_devconf::CAP_OATH),
];

fn settings(p: &mut Profile, source: Option<&Path>, validate_only: bool) -> Result<Value> {
    let secrets: Value = if let Some(path) = source.filter(|_| !validate_only) {
        store::secret_file(path).context("cannot read --secrets file")?;
        parse(&fs::read_to_string(path)?)?
    } else {
        json!({})
    };
    let mut out = json!({});
    for (app, fields, table) in [
        (
            "fido",
            &["pin", "always_uv", "min_pin_length"][..],
            p.fido.take(),
        ),
        ("piv", &["pin", "puk"], p.piv.take()),
        ("device", &["pin"], p.device.take()),
        ("openpgp", &["user_pin", "admin_pin"], p.openpgp.take()),
        ("oath", &["password"], p.oath.take()),
        ("otp", &["slot1", "slot2"], p.otp.take()),
        ("led", &["brightness"], p.led.take()),
        ("management", &["enabled"], p.management.take()),
    ] {
        let Some(table) = table else { continue };
        for (field, v) in table.as_object().context("expected profile table")? {
            ensure!(fields.contains(&field.as_str()), "unknown field in {app}");
            let key = format!("{app}.{field}");
            let value = match field.as_str() {
                "brightness" => {
                    ensure!(
                        v.as_u64().is_some_and(|n| n <= 255),
                        "led.brightness must be 0 to 255"
                    );
                    v
                }
                "enabled" => {
                    let apps = v.as_array().context("management.enabled requires a list")?;
                    ensure!(
                        !apps.is_empty()
                            && apps.iter().all(|n| n
                                .as_str()
                                .is_some_and(|s| APPLICATIONS.iter().any(|(app, _)| *app == s))),
                        "invalid enabled applications"
                    );
                    v
                }
                "always_uv" => {
                    ensure!(v.is_boolean(), "{key} must be a boolean");
                    v
                }
                "min_pin_length" => {
                    ensure!(
                        v.as_u64().is_some_and(|n| (4..=63).contains(&n)),
                        "invalid {key}"
                    );
                    v
                }
                _ => {
                    let value = if let Some(obj) = v.as_object() {
                        ensure!(obj.len() == 1, "invalid reference in {key}");
                        let name = v["secret"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .with_context(|| format!("invalid reference in {key}"))?;
                        if validate_only {
                            &v["secret"]
                        } else {
                            &secrets[name]
                        }
                    } else {
                        v
                    };
                    ensure!(
                        value
                            .as_str()
                            .is_some_and(|s| !s.is_empty() && s.len() <= 127 && !s.contains('\0')),
                        "missing or invalid {key}"
                    );
                    if app == "otp" && !(validate_only && v.is_object()) {
                        ensure!(
                            value.as_str().is_some_and(
                                |s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
                            ),
                            "HOTP requires 40 hexadecimal digits"
                        );
                    }
                    value
                }
            };
            out[app][field] = value.clone();
        }
    }
    ensure!(
        out.get("fido").is_none() || out["fido"]["pin"].is_string(),
        "FIDO settings require fido.pin"
    );
    Ok(out)
}

pub(super) fn resolve(args: &NewKey) -> Result<Build> {
    resolve_build(args, BuildMode::Run)
}
pub(super) fn literals(doc: &Value) -> bool {
    ["device", "fido", "piv", "openpgp", "oath", "otp"]
        .iter()
        .any(|&app| {
            doc[app]
                .as_object()
                .is_some_and(|fields| fields.values().any(Value::is_string))
        })
}

pub(super) struct Template {
    pub id: &'static str,
    pub name: &'static str,
    fields: fn() -> Value,
}

// Library names cannot contain '/'. A template reference stays read-only
// across the desktop, the spawned owner and the profile validator.
pub(super) const TEMPLATES: &[Template] = &[
    Template {
        id: "builtin/everyday",
        name: "Everyday",
        fields: || json!({"version":1}),
    },
    Template {
        id: "builtin/touchscreen",
        name: "Touchscreen",
        fields: || json!({"version":1,"build":{"board":DISPLAY}}),
    },
    Template {
        id: "builtin/fido-only",
        name: "FIDO only",
        fields: || json!({"version":1,"usb":{"interfaces":["fido"]}}),
    },
    Template {
        id: "builtin/strict-sign-in",
        name: "Strict sign-in",
        fields: || {
            json!({
                "version":1,
                "build":{"board":DISPLAY,"features":["strict-up"]},
                "device":{"pin":{"secret":"screen_pin"}},
                "fido":{"pin":{"secret":"client_pin"},"min_pin_length":6,"always_uv":true}
            })
        },
    },
];

fn read_input(path: &Path) -> Result<(String, Option<String>)> {
    let Some(name) = path.to_str().and_then(|s| s.strip_prefix('@')) else {
        return Ok((fs::read_to_string(path).context("read key profile")?, None));
    };
    if let Some(template) = TEMPLATES.iter().find(|t| t.id == name) {
        return Ok((toml::to_string(&(template.fields)())?, None));
    }
    let entry = library::Catalog::open()?.find(library::Kind::Profile, name)?;
    let id = entry.info["id"].as_str().context("missing profile ID")?;
    let text = fs::read_to_string(entry.dir.join("profile.toml")).context("read key profile")?;
    Ok((text, Some(id.into())))
}

pub(super) fn read_profile(path: &Path) -> Result<String> {
    Ok(read_input(path)?.0)
}

fn load(args: &NewKey) -> Result<Profile> {
    Ok(load_input(args)?.0)
}

fn load_input(args: &NewKey) -> Result<(Profile, Option<history::Origin>)> {
    let (txt, id) = match &args.profile {
        Some(path) => read_input(path)?,
        None => ("version = 1".into(), None),
    };
    let mut p: Profile = parse(&txt)?;
    ensure!(p.version == 1, "unsupported profile version");
    let origin = id.map(|id| history::Origin::new(id, &p));
    if let Some(rev) = &args.revision {
        ensure!(
            p.build.revision.as_ref().is_none_or(|s| s == rev),
            "conflicting build.revision and --revision"
        );
        p.build.revision = Some(rev.clone());
    }
    if let Some(rev) = &p.build.revision {
        source::validate(rev)?;
    }
    Ok((p, origin))
}
pub(super) fn build(
    args: &NewKey,
    local: Option<&Path>,
    stopping: &AtomicBool,
) -> Result<(Value, bool)> {
    let p = load(args)?;
    let rev = p.build.revision.as_deref();
    ensure!(
        args.image.is_none() || (local.is_none() && rev.is_none()),
        "cannot select sources for --image"
    );
    ensure!(
        args.image.is_none()
            || (args.features.is_none() && p.build.features.as_ref().is_none_or(Vec::is_empty)),
        "cannot attest features of a supplied ELF"
    );
    let from_source = args.build_id.is_none()
        && (local.is_some()
            || rev.is_some()
            || args.features.is_some()
            || p.build.features.as_ref().is_some_and(|f| !f.is_empty())
            || p.build.board.as_ref().is_some_and(|s| s.ends_with("-v2")));
    if local.is_none() && rev.is_none() && args.build_id.is_none() {
        if let Some(flags) = &p.build.features {
            cache::effective(flags)?;
        }
        if let Some(flags) = &args.features {
            cache::effective(&flags.split(',').map(str::to_owned).collect::<Vec<_>>())?;
        }
    }
    let sources = if from_source {
        eprintln!(
            "Using {}. Cargo build scripts and native workers run with your permissions.",
            local
                .map(|v| v.display().to_string())
                .unwrap_or_else(|| rev.unwrap_or("bundled sources").to_owned())
        );
        Some(source::obtain(args, local, rev)?)
    } else {
        None
    };
    let mut rows = json!({});
    let mut success = true;
    for backend in [Backend::Native, Backend::Picoem] {
        if args.backend != Backend::Both && args.backend != backend {
            continue;
        }
        let mut key = args.clone();
        key.backend = backend;
        ensure!(!stopping.load(Ordering::Relaxed), "build interrupted");
        let mode = sources
            .as_ref()
            .map_or(BuildMode::Check, BuildMode::Compile);
        let result = resolve_build(&key, mode);
        // Ctrl+C also reaches Cargo. Drop the working copy before returning
        // instead of treating its exit as a reason to build the other backend.
        ensure!(!stopping.load(Ordering::Relaxed), "build interrupted");
        match result {
            Ok(mut b) => {
                if let (Some(rev), Some(src)) = (rev, &sources) {
                    if let Ok(previous) = cache::source_reference(args, rev)
                        && previous["revision"] != src.revision
                    {
                        eprintln!(
                            "{rev} moved from {} to {}",
                            previous["revision"], src.revision
                        );
                        b.metadata["previous_revision"] = previous["revision"].clone();
                    }
                    cache::pin(args, rev, src)?;
                }
                rows[backend.name()] = b.metadata;
            }
            Err(e) if args.backend == Backend::Both => {
                success = false;
                rows[backend.name()] = json!({"error":format!("{e:#}")})
            }
            Err(e) => {
                return Err(e).with_context(|| format!("{} device build failed", backend.name()));
            }
        }
    }
    Ok((
        if args.backend == Backend::Both {
            rows
        } else {
            rows.take()[args.backend.name()].clone()
        },
        success,
    ))
}

enum BuildMode<'a> {
    Run,
    Check,
    Desktop(&'a dyn Fn()),
    Compile(&'a source::Sources),
}

fn stored_build(args: &NewKey) -> Result<Option<Value>> {
    let Some(src) = args.restore.as_ref().or(args.store.as_ref()) else {
        return Ok(None);
    };
    if !src.join(".rs-key-lab").is_file() {
        return Ok(None);
    }
    [".build.json", "manifest.json"]
        .map(|file| src.join(file))
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| store::read(&path))
        .transpose()
}

// A profile, saved state or exact build can select a touchscreen without a preview.
pub(super) fn apply_desktop_input(args: &mut NewKey) -> Result<()> {
    if !args.free_button {
        return Ok(());
    }
    args.free_button = if args.auto || args.board.as_deref() == Some("display") {
        false
    } else if let Some(id) = args.device.as_deref().or(args.snapshot.as_deref()) {
        let kind = if args.device.is_some() {
            library::Kind::Device
        } else {
            library::Kind::Snapshot
        };
        library::Catalog::open()?.find(kind, id)?.info["board"] == "default"
    } else if let Some(info) = stored_build(args)? {
        info["board"] == "default"
    } else if let Some(board) = load(args)?.build.board {
        board == "default"
    } else if let Some(id) = &args.build_id {
        cache::by_id(args, id)?.manifest["plan"]["board"] == "default"
    } else {
        true
    };
    Ok(())
}

// Resolve before creating a library entry or starting the owner's boot timer.
pub(super) fn prepare_desktop(args: &mut NewKey, building: &dyn Fn()) -> Result<()> {
    if args.device.is_some()
        || args.snapshot.is_some()
        || args.restore.is_some()
        || args.image.is_some()
        || args.build_id.is_some()
        || args.revision.is_some()
        || (args.profile.is_none() && args.features.is_none())
    {
        return Ok(());
    }
    let build = resolve_build(args, BuildMode::Desktop(building))?;
    args.build_id = build.metadata["build_id"].as_str().map(str::to_owned);
    Ok(())
}

fn resolve_build(args: &NewKey, mode: BuildMode<'_>) -> Result<Build> {
    let validate_only = !matches!(mode, BuildMode::Run);
    let source = match mode {
        BuildMode::Compile(src) => Some(src),
        _ => None,
    };
    ensure!(
        args.backend != Backend::Both,
        "choose native or picoem for one key"
    );
    let (mut p, origin) = load_input(args)?;
    let mut exact = args.build_id.clone();
    let mut saved_revision = None;
    let mut saved_build = None;
    let settings = settings(&mut p, args.secrets.as_deref(), validate_only)?;
    if let Some(info) = stored_build(args)? {
        ensure!(
            args.profile.is_none(),
            "cannot apply a profile over a store"
        );
        saved_build = Some(info.clone());
        saved_revision = info["revision"].as_str().map(str::to_owned);
        if let Some(id) = info["build_id"].as_str() {
            ensure!(
                exact.as_deref().is_none_or(|s| s == id),
                "stored build_id differs"
            );
            exact = Some(id.to_owned());
        }
        if let Some(r) = info["requested_revision"].as_str() {
            ensure!(
                p.build.revision.as_deref().is_none_or(|s| s == r),
                "stored revision differs"
            );
            p.build.revision = Some(r.to_owned());
        }
        p.build.board = info["board"].as_str().map(str::to_owned);
        p.build.features = Some(serde_json::from_value(info["features"].clone())?);
        if let Some(usb) = info.get("usb") {
            p.usb = serde_json::from_value(usb.clone())?;
        }
        p.identity.chip_id = info["identity"].as_str().map(str::to_owned);
    }
    let mut cached = exact
        .as_deref()
        .map(|id| cache::by_id(args, id))
        .transpose()?;
    if let Some(ref entry) = cached {
        let plan = &entry.manifest["plan"];
        if p.build.board.is_none() {
            p.build.board = plan["board"].as_str().map(str::to_owned);
        }
        if p.build.features.is_none() && args.features.is_none() {
            p.build.features = Some(serde_json::from_value(plan["features"].clone())?)
        }
    }
    let board = p
        .build
        .board
        .as_deref()
        .unwrap_or(if args.board.as_deref() == Some("display") {
            DISPLAY
        } else {
            "default"
        });

    let display = board != "default";
    ensure!(
        board == "default" || board == DISPLAY || args.backend == Backend::Picoem,
        "this board needs a matching picoem firmware ELF"
    );
    ensure!(
        args.board
            .as_ref()
            .is_none_or(|s| (s == "display") == display),
        "stored board differs"
    );
    ensure!(
        !display || !args.auto && !args.free_button,
        "display requires panel input"
    );
    ensure!(
        display || settings.get("device").is_none(),
        "device.pin requires display"
    );
    validate_device(&p, &settings)?;
    let phy = if args.image.is_some() {
        let expected = Usb {
            vid: p.usb.vid,
            pid: p.usb.pid,
            ..Usb::default()
        };
        ensure!(
            p.usb == expected && (expected.vid.is_none() || args.usbredir.is_none()),
            "custom ELF accepts only an expected usb.vid and usb.pid pair over USB/IP"
        );
        // Verify the pair against the live export. Writing it to EF_PHY would
        // hide a mismatch between the profile and the supplied firmware.
        Usb::default().phy(p.presence)?
    } else if args.profile.is_some() {
        p.usb.phy(p.presence)?
    } else {
        rsk_phy::PhyData::default()
    };
    ensure!(
        !args.wait_pcsc || p.usb.has("ccid"),
        "--wait-pcsc needs CCID"
    );
    ensure!(
        args.features.is_none() || p.build.features.is_none(),
        "choose one feature source"
    );
    let mut features: Vec<String> = args
        .features
        .as_deref()
        .map(|s| s.split(',').map(str::to_owned).collect())
        .or(p.build.features)
        .unwrap_or_default();
    features.sort();
    features.dedup();
    let requested = p.build.revision.as_deref();
    ensure!(
        args.image.is_none() || (requested.is_none() && exact.is_none() && source.is_none()),
        "cannot select a revision or a build for --image"
    );
    if let Some(src) = source {
        cached = Some(cache::compile(args, board, &features, src)?);
    } else if cached.is_none()
        && (requested.is_some()
            || (args.image.is_none()
                && (board.ends_with("-v2")
                    || (!features.is_empty()
                        && (args.backend == Backend::Picoem
                            || cache::effective(&features)?
                                != cache::effective(&compiled_features())?)))))
    {
        cached = Some(
            match (cache::find(args, board, &features, requested)?, mode) {
                (Some(entry), _) => entry,
                // A profile may name a remote revision. Only an explicit build can fetch it.
                (None, BuildMode::Desktop(building))
                    if requested.is_none() && saved_build.is_none() =>
                {
                    building();
                    let src = source::obtain(args, None, None)
                        .context("Could not unpack bundled device sources")?;
                    cache::compile(args, board, &features, &src).with_context(|| {
                        format!(
                            "Could not build {} from bundled sources",
                            args.backend.name()
                        )
                    })?
                }
                (None, _) => bail!(
                    "offline build not found, use rsk-emu build --backend {} with the same profile or --build-id",
                    args.backend.name()
                ),
            },
        );
    }
    if let Some(artifact) = &cached {
        let plan = &artifact.manifest["plan"];
        let enabled = cache::expand(&cache::recorded(&artifact.manifest)?, &features)?;
        ensure!(
            plan["backend"] == args.backend.name()
                && plan["target"] == compiler::target(args.backend)
                && plan["board"] == board
                && plan["enabled"] == json!(enabled),
            "requested settings differ from build"
        );
        if let Some(rev) = requested {
            let pinned = if let Some(saved) = saved_revision.as_ref() {
                json!(saved)
            } else if cache::commit_id(rev) {
                json!(rev.to_ascii_lowercase())
            } else if let Some(src) = source {
                json!(src.revision)
            } else {
                cache::pinned_revision(args, rev, plan)?
            };
            ensure!(
                pinned == plan["revision"],
                "build.revision conflicts with the selected build id"
            );
        }
        if args.backend == Backend::Native {
            ensure!(
                plan["protocol"] == crate::native_info::PROTOCOL,
                "incompatible worker protocol"
            )
        }
        features = serde_json::from_value(plan["features"].clone())?;
    }
    let mut executable = std::env::current_exe()?;
    let mut tmp = None;
    let mut embedded = None;
    let mut image = match args.backend {
        Backend::Native => {
            ensure!(args.image.is_none(), "--image requires picoem");
            if let Some(ref entry) = cached {
                executable = entry.path.clone()
            } else {
                features = compiled_features();
            }
            None
        }
        Backend::Both => bail!("choose a single backend"),
        Backend::Picoem => {
            ensure!(
                features.is_empty() || args.image.is_none(),
                "cannot attest features of a supplied ELF"
            );
            ensure!(
                p.usb.serial.is_none(),
                "picoem uses the firmware USB serial, usb.serial requires native"
            );
            let path = if let Some(path) = &args.image {
                let path = path.canonicalize()?;
                let bytes = fs::read(&path)?;
                let elf = crate::image::elf::Elf::parse(&bytes)
                    .map_err(anyhow::Error::msg)
                    .context("invalid firmware ELF")?;
                ensure!(
                    bytes.get(18..20) == Some(&40_u16.to_le_bytes()[..])
                        && !elf.segments.is_empty(),
                    "expected an ARM ELF with loadable segments"
                );
                path
            } else if let Some(ref entry) = cached {
                entry.path.clone()
            } else {
                let bytes = bundled_image(display);
                ensure!(
                    !bytes.is_empty(),
                    "no bundled firmware, use --image <combined.elf>"
                );
                if validate_only {
                    embedded = Some(format!("{:x}", Sha256::digest(bytes)));
                    PathBuf::new()
                } else {
                    let file = tempfile::NamedTempFile::new()?;
                    fs::write(file.path(), bytes)?;
                    let path = file.path().to_owned();
                    tmp = Some(file);
                    path
                }
            };
            Some(path)
        }
    };
    let hash = if let Some(hash) = embedded {
        hash
    } else {
        digest(image.as_ref().unwrap_or(&executable))?
    };
    let enabled = if let Some(entry) = &cached {
        serde_json::from_value(entry.manifest["plan"]["enabled"].clone())?
    } else {
        cache::effective(&features)?
    };
    let mut metadata = json!({"version":env!("RSK_RELEASE_VERSION"),"backend":args.backend.name(),"sha256":hash,
        "board":board,"features":features,"enabled":enabled,"vid":p.usb.ids().0,"pid":p.usb.ids().1,
        "interfaces":(["fido","ccid","otp"].into_iter().filter(|s|p.usb.has(s)).collect::<Vec<_>>()),
        "auto_touch_ms":if args.auto {args.auto_touch_ms} else {0},
        "presence":if display {"panel"} else if args.auto {"auto"} else if args.free_button {"button"} else {"manual"}});
    metadata["control_api"] = json!(1);
    metadata["emulator_revision"] = json!(env!("RSK_SOURCE_REVISION"));
    metadata["presence_timeout_s"] = json!(phy.presence_timeout);
    metadata["configured"] = json!(
        settings
            .as_object()
            .into_iter()
            .flat_map(|o| o.keys())
            .collect::<Vec<_>>()
    );
    metadata["requested_revision"] = json!(requested);
    metadata["target"] = json!(compiler::target(args.backend));
    if let Some(entry) = &cached {
        let m = &entry.manifest;
        metadata["worker"] = m["worker"].clone();
        if let Some(hash) = m["plan"].get("worker_hash") {
            metadata["worker_hash"] = hash.clone();
        }
        metadata["build_id"] = m["build_id"].clone();
        metadata["revision"] = m["plan"]["revision"].clone();
        metadata["source_hash"] = m["plan"]["source_hash"].clone();
        metadata["source"] = m["origin"].clone();
        metadata["modified"] = m["modified"].clone();
    } else if args.image.is_some() {
        metadata["source"] = json!("external");
        metadata["revision"] = Value::Null;
    } else {
        metadata["source"] = json!("builtin");
        metadata["revision"] = json!(source::REVISION);
        metadata["source_hash"] = json!(source::BUILTIN);
        if image.is_none() {
            metadata["worker_hash"] = json!(env!("RSK_WORKER_HASH"));
            metadata["worker"] = crate::native_info::identity();
        }
    }
    if let Some(record) = saved_build
        && let Some(root) = std::env::var_os("RSK_EMU_PREVIOUS")
        && let Some(path) =
            previous::select(Path::new(&root), args.backend, display, &record, &metadata)?
    {
        if args.backend == Backend::Native {
            executable = path;
            metadata
                .as_object_mut()
                .context("missing build metadata")?
                .remove("worker_hash");
        } else {
            image = Some(path);
            tmp = None;
        }
        metadata["source"] = json!("external");
        metadata["revision"] = record["revision"].clone();
        metadata["source_hash"] = record["source_hash"].clone();
        metadata["sha256"] = record["artifacts"][args.backend.name()].clone();
    }
    Ok(Build {
        origin,
        executable,
        metadata,
        display,
        settings,
        phy,
        image,
        _temp: tmp,
        _lease: cached.map(|entry| entry.lock),
        usb: p.usb,
        identity: p.identity.chip_id,
    })
}
