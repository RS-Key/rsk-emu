// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Build the desktop, board images and browser page from locked inputs.
#[path = "../../build_env.rs"]
mod build_env;
mod web;

const ARM: &str = "thumbv8m.main-none-eabihf";

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn cargo(operation: &str) -> Command {
    let mut cmd = Command::new("cargo");
    build_env::reset(&mut cmd);
    cmd.arg(operation);
    if let Some(path) = env::var_os("RSK_EMU_CONFIG") {
        cmd.arg("--config").arg(path);
    }
    cmd
}

fn capture(command: &mut Command) -> Result<String> {
    let out = command.output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn digest(file: &Path) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(fs::read(file).with_context(|| file.display().to_string())?)
    ))
}

fn verify_embedded(binary: &[u8], image: &[u8], name: &str) -> Result<()> {
    ensure!(
        !image.is_empty() && binary.windows(image.len()).any(|window| window == image),
        "host binary does not contain the expected {name}"
    );
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

struct Sources {
    picoem: String,
    checkout: PathBuf,
    firmware: PathBuf,
    revision: String,
}

fn revision(root: &Path) -> String {
    if !root.join(".git").exists() {
        return "unknown".into();
    }
    capture(
        Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "HEAD"]),
    )
    .unwrap_or_else(|_| "unknown".into())
}

fn sources(target: &str, manifest: &str) -> Result<Sources> {
    let data: Value = serde_json::from_str(&capture(cargo("metadata").args([
        "--format-version",
        "1",
        "--locked",
        "--manifest-path",
        manifest,
        "--filter-platform",
        target,
    ]))?)?;
    let packages = data["packages"].as_array().context("missing packages")?;
    let package = |name: &str| -> Result<(&Value, PathBuf)> {
        let mut items = packages.iter().filter(|p| p["name"] == name);
        let item = items.next().with_context(|| format!("missing {name}"))?;
        ensure!(items.next().is_none(), "multiple sources for {name}");
        let path = Path::new(item["manifest_path"].as_str().context("missing manifest")?)
            .ancestors()
            .nth(3)
            .context("invalid package root")?;
        Ok((item, path.to_owned()))
    };
    let (core, checkout) = package("rp2350-emu")?;
    let (library, firmware) = package("rsk-led")?;
    let revision = library["source"]
        .as_str()
        .and_then(|s| s.rsplit_once('#'))
        .map(|(_, id)| id.to_owned())
        .unwrap_or_else(|| revision(&firmware));
    Ok(Sources {
        picoem: core["source"]
            .as_str()
            .context("expected pinned Picoem git revision")?
            .to_owned(),
        checkout,
        firmware,
        revision,
    })
}

// A restored Cargo cache can have a personal path in both DWARF and panic
// locations. Append flags to the target config to preserve the ARM link flags.
fn remap_flags(root: &Path) -> Result<[String; 2]> {
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|dir| PathBuf::from(dir).join(".cargo"))
        })
        .context("set CARGO_HOME for a portable build")?;
    Ok([
        format!(
            "--remap-path-prefix={}=/cargo",
            std::path::absolute(home)?.display()
        ),
        format!("--remap-path-prefix={}=/source", root.display()),
    ])
}

fn remap(target: &str, root: &Path) -> Result<String> {
    Ok(format!(
        "target.{target}.rustflags={}",
        serde_json::to_string(&remap_flags(root)?)?
    ))
}

fn board(root: &Path, dir: &Path, display: bool) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    // Run the same Rust entry point as the firmware's shell wrapper, including
    // both TrustZone link stages and the partition table.
    let tool = dir.join(format!("compose{}", env::consts::EXE_SUFFIX));
    let mut compile = Command::new("rustc");
    build_env::reset(&mut compile);
    ensure!(
        compile
            .current_dir(root)
            .args(["--edition=2024", "scripts/build/host.rs", "-o"])
            .arg(&tool)
            .status()?
            .success(),
        "firmware builder compilation failed"
    );
    let mut cmd = Command::new(tool);
    build_env::reset(&mut cmd);
    if display {
        cmd.env("FLASH_SIZE", "16M").env("LED_KIND", "none");
    }
    ensure!(
        cmd.current_dir(root)
            .arg(dir)
            .arg(dir)
            .args([
                if display { "display" } else { "" },
                "1",
                "1",
                "2",
                "--config"
            ])
            .arg(remap(ARM, root)?)
            .status()?
            .success(),
        "firmware image build failed"
    );
    Ok(dir.join("combined.elf"))
}

// Seed once to keep transitive Git revisions (including Embassy) unchanged.
fn local(web: bool, target: &str) -> Result<()> {
    let (manifest, seed, lock, config) = if web {
        (
            "web/Cargo.toml",
            "web/Cargo.lock",
            "target/local/web/Cargo.lock",
            ".cargo/local-web.toml",
        )
    } else {
        (
            "Cargo.toml",
            "Cargo.lock",
            "target/local/Cargo.lock",
            ".cargo/local-rs-key.toml",
        )
    };
    let lock = Path::new(lock);
    if !lock.try_exists()? {
        fs::create_dir_all(lock.parent().unwrap())?;
        fs::copy(seed, lock)?;
    }
    let mut cmd = Command::new("cargo");
    build_env::reset(&mut cmd);
    cmd.args([
        "metadata",
        "--format-version",
        "1",
        "--manifest-path",
        manifest,
        "--config",
        config,
        "--filter-platform",
        target,
    ]);
    let first = capture(&mut cmd)?;
    let frozen = capture(cmd.arg("--locked"))?;
    ensure!(first == frozen, "local resolution did not stabilize");
    println!(
        "{} ready, use cargo --config {config} build --locked --manifest-path {manifest}",
        lock.display()
    );
    Ok(())
}

fn main() -> Result<()> {
    let project = env::current_dir()?;
    ensure!(
        project.join("bundle/Cargo.toml").is_file(),
        "run cargo emu from the emulator root"
    );
    let opts: Vec<_> = env::args().skip(1).collect();
    ensure!(
        opts.is_empty()
            || opts == ["doctor"]
            || opts == ["images"]
            || opts == ["host"]
            || opts == ["web"]
            || opts == ["local"]
            || opts == ["local", "web"],
        "usage: cargo emu [doctor|images|host|web|local [web]]"
    );
    let is_web = opts == ["web"];
    if is_web {
        web::check_tools()?;
    }
    let rust = capture(Command::new("rustc").arg("-vV"))?;
    let host = rust
        .lines()
        .find_map(|s| s.strip_prefix("host: "))
        .context("missing host triple")?;
    if opts == ["local"] {
        return local(false, host);
    }
    if opts == ["local", "web"] {
        return local(true, web::TARGET);
    }
    let inputs = if is_web {
        sources(web::TARGET, "web/Cargo.toml")?
    } else {
        sources(host, "Cargo.toml")?
    };
    let Sources {
        picoem: source,
        checkout,
        firmware: root,
        revision: firmware_revision,
    } = inputs;
    let dir = env::current_dir()?.join("target/rsk-emu");
    let revision = env::var("RSK_SOURCE_REVISION").unwrap_or_else(|_| revision(&project));
    let rom_dir = checkout.join("roms/rp2350");
    let rom = rom_dir.join("bootrom-combined.bin");
    let rom_hash = digest(&rom)?;
    ensure!(
        rom_hash == fs::read_to_string(rom.with_extension("bin.sha256"))?.trim(),
        "BootROM checksum mismatch"
    );
    if is_web {
        return web::build(&project, &rom_dir);
    }
    if opts == ["doctor"] {
        if !rust.starts_with("rustc 1.99.1 ") {
            eprintln!(
                "Firmware layout was checked with Rust 1.99.1. Other compilers can fail the SRAM placement checks."
            );
        }
        for (tool, arg) in [
            (build_env::ARM_GCC, "--version"),
            ("arm-none-eabi-objcopy", "--version"),
            ("arm-none-eabi-nm", "--version"),
            ("flip-link", "--help"),
            ("picotool", "version"),
        ] {
            let output = Command::new(tool)
                .arg(arg)
                .output()
                .with_context(|| format!("install {tool}"))?;
            ensure!(
                tool == "flip-link" || output.status.success(),
                "{tool} did not run"
            );
            if tool == build_env::ARM_GCC {
                build_env::check_gateway(Command::new(tool))?;
            }
            println!("{tool} found");
        }
        let lib =
            capture(Command::new("rustc").args(["--print", "target-libdir", "--target", ARM]))?;
        ensure!(
            fs::read_dir(lib).is_ok_and(|mut dir| dir
                .any(|f| f.is_ok_and(|f| f.file_name().to_string_lossy().starts_with("libcore-")))),
            "install target {}",
            ARM
        );
        if cfg!(target_os = "linux") {
            ensure!(
                Command::new("pkg-config")
                    .args(["--exists", "libpcsclite"])
                    .status()?
                    .success(),
                "install libpcsclite development files"
            );
        }
        println!("{host} + {}\n{source}\nBootROM {rom_hash}", ARM);
        return Ok(());
    }
    let licenses = dir.join("licenses");
    fs::create_dir_all(&licenses)?;
    for file in ["LICENSE-AGPL", "LICENSE-APACHE", "LICENSE-MIT"] {
        fs::copy(checkout.join(file), licenses.join(file))?;
    }
    let notice = fs::read_to_string("NOTICE")?;
    let picoem = fs::read_to_string(checkout.join("NOTICE"))?;
    fs::write(licenses.join("NOTICE"), format!("{notice}\n{picoem}"))?;
    fs::copy(rom_dir.join("LICENSE.TXT"), licenses.join("bootrom.txt"))?;
    fs::copy("LICENSE", licenses.join("LICENSE"))?;
    // The host jobs reuse the exact same images. No board toolchain runs
    // in the Windows, macOS or portable Linux packaging environment.
    let assets = dir.join("images");
    let inputs = assets.join("inputs.json");
    let button = assets.join("button.elf");
    let panel = assets.join("display.elf");
    let host_only = opts == ["host"];
    if !host_only {
        fs::create_dir_all(&assets)?;
        fs::copy(board(&root, &dir.join("button"), false)?, &button)?;
        fs::copy(board(&root, &dir.join("display"), true)?, &panel)?;
    }
    let firmware = json!({"revision":firmware_revision,"picoem":source,"bootrom":rom_hash,
        "button":digest(&button)?,"display":digest(&panel)?,
        "button_features":[],"display_features":["display"]});
    if host_only {
        let expected: Value = serde_json::from_slice(&fs::read(&inputs)?)?;
        ensure!(
            firmware_revision != "unknown" && firmware == expected,
            "firmware inputs differ from this checkout"
        );
    } else {
        fs::write(&inputs, serde_json::to_string_pretty(&firmware)?)?;
        if opts == ["images"] {
            println!("{}", assets.display());
            return Ok(());
        }
    }
    let mut crates = std::collections::BTreeSet::new();
    for row in capture(cargo("tree").args([
        "--locked",
        "--manifest-path",
        "Cargo.toml",
        "-p",
        "rsk-emu",
        "--target",
        host,
        "--edges",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p}",
    ]))?
    .lines()
    {
        let mut words = row.split_whitespace();
        let name = words.next().context("missing crate name")?;
        let version = words
            .next()
            .and_then(|v| v.strip_prefix('v'))
            .context("missing cargo version")?;
        if name != "rsk-emu" {
            crates.insert((name.to_owned(), version.to_owned()));
        }
    }
    let mut cmd = cargo("build");
    if host.ends_with("-windows-msvc") {
        cmd.args(["--features", "windows-launcher"]);
    }
    cmd.args([
        "--locked",
        "--target",
        host,
        "--manifest-path",
        "Cargo.toml",
        "--release",
        "--target-dir",
    ])
    .arg(dir.join("host"))
    .arg("--config")
    .arg(remap(host, &project)?)
    // Restored artifacts can predate a cached host build at exactly the same path.
    .env(
        "RSK_EMU_RESOURCE_HASH",
        format!("{:x}", Sha256::digest(serde_json::to_vec(&firmware)?)),
    )
    .env("RSK_EMU_ELF", &button)
    .env("RSK_EMU_DISPLAY_ELF", &panel)
    .env("RSK_EMU_ROM", &rom)
    .env("RSK_SOURCE_REVISION", &revision);
    ensure!(cmd.status()?.success(), "emulator build failed");
    let exe = format!("rsk-emu{}", env::consts::EXE_SUFFIX);
    let bin = dir.join(&exe);
    let built = dir.join("host").join(host).join("release").join(exe);
    let bytes = fs::read(&built)?;
    for (name, path) in [("button", &button), ("display", &panel), ("bootrom", &rom)] {
        let image = fs::read(path)?;
        ensure!(
            firmware[name] == format!("{:x}", Sha256::digest(&image)),
            "{name} changed during host build"
        );
        verify_embedded(&bytes, &image, name)?;
    }
    fs::copy(&built, &bin)?;
    let cap: Value = serde_json::from_str(&capture(Command::new(&bin).args([
        "doctor",
        "--json",
        "--export-only",
    ]))?)?;
    ensure!(
        cap["bundled_revision"] == firmware_revision && cap["emulator_revision"] == revision,
        "embedded sources differ from the build inputs"
    );
    let mut manifest = json!({"version":cap["version"],"host":host,"revision":revision,"firmware_revision":firmware_revision,"picoem":source,
        "crates":crates,"rustc":rust,"profile":"release","button_features":[],"display_features":["display"],
        "sha256":{"button":firmware["button"],"display":firmware["display"],"bootrom":rom_hash,
                  "worker":cap["worker_hash"],"source":cap["source_hash"],"binary":digest(&bin)?}});
    if host.ends_with("-windows-msvc") {
        let gui = dir.join("RS-Key Emulator.exe");
        fs::copy(built.with_file_name("rsk-emu-gui.exe"), &gui)?;
        manifest["sha256"]["launcher"] = json!(digest(&gui)?);
    }
    fs::write(
        dir.join("build.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    println!("{}", bin.display());
    Ok(())
}
