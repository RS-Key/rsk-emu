// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Assemble the static browser application without a platform shell.

use super::{capture, cargo};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const TARGET: &str = "wasm32-unknown-unknown";

pub fn check_tools() -> Result<()> {
    let manifest = fs::read_to_string("web/Cargo.toml").context("read web/Cargo.toml")?;
    let pin = manifest
        .lines()
        .find_map(|line| line.strip_prefix("wasm-bindgen = \"=")?.strip_suffix('"'))
        .context("missing exact wasm-bindgen version in web/Cargo.toml")?;
    let install = format!("run cargo install wasm-bindgen-cli --version {pin} --locked");
    let version = capture(Command::new("wasm-bindgen").arg("--version"))
        .with_context(|| format!("cannot run wasm-bindgen on PATH, {install}"))?;
    ensure!(
        version.split_whitespace().nth(1) == Some(pin),
        "found {version}, {install}"
    );
    capture(Command::new("wasm-opt").arg("--version")).context(
        "cannot run wasm-opt on PATH, install Binaryen and add its bin directory to PATH",
    )?;
    Ok(())
}

fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    fs::copy(from, to).with_context(|| format!("copy {} to {}", from.display(), to.display()))?;
    Ok(())
}

pub fn build(project: &Path, rom: &Path) -> Result<()> {
    let target = project.join("target/web-build");
    let stage = target.join("page");
    let out = project.join("target/web");
    ensure!(
        !out.exists()
            || out.join("rsk_emu_bg.wasm").is_file()
            || fs::read_dir(&out)?.next().is_none(),
        "target/web contains unrelated files"
    );
    let mut flags = vec!["--cfg".to_owned(), "cpubits=\"32\"".to_owned()];
    flags.extend(super::remap_flags(project)?);
    ensure!(
        cargo("build")
            .args([
                "--locked",
                "--release",
                "--manifest-path",
                "web/Cargo.toml",
                "--target",
                TARGET,
                "--target-dir"
            ])
            .arg(&target)
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
            .status()
            .context("run cargo build")?
            .success(),
        "web compilation failed"
    );
    fs::create_dir_all(&stage).context("create target/web-build/page")?;
    for name in ["rsk_emu.js", "rsk_emu_bg.wasm", "optimized.wasm"] {
        let path = stage.join(name);
        if path.try_exists()? {
            fs::remove_file(&path).with_context(|| format!("clear {}", path.display()))?;
        }
    }
    let wasm = target.join(TARGET).join("release/rsk_emu_web.wasm");
    ensure!(
        Command::new("wasm-bindgen")
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-name",
                "rsk_emu",
                "--out-dir"
            ])
            .arg(&stage)
            .arg(wasm)
            .status()
            .context("run wasm-bindgen")?
            .success(),
        "wasm-bindgen failed"
    );
    let optimized = stage.join("optimized.wasm");
    ensure!(
        Command::new("wasm-opt")
            .arg("-O3")
            .arg(stage.join("rsk_emu_bg.wasm"))
            .arg("-o")
            .arg(&optimized)
            .status()
            .context("run wasm-opt")?
            .success(),
        "wasm-opt failed"
    );
    fs::create_dir_all(&out).context("create target/web")?;
    for item in fs::read_dir("web/static").context("read web/static")? {
        let item = item?;
        ensure!(item.file_type()?.is_file(), "unexpected web asset");
        copy(item.path(), out.join(item.file_name()))?;
    }
    copy("packaging/rsk-emu.svg", out.join("icon.svg"))?;
    copy(rom.join("bootrom-combined.bin"), out.join("bootrom.bin"))?;
    copy(rom.join("LICENSE.TXT"), out.join("bootrom-LICENSE.txt"))?;
    copy("LICENSE", out.join("LICENSE.txt"))?;
    copy(stage.join("rsk_emu.js"), out.join("rsk_emu.js"))?;
    copy(optimized, out.join("rsk_emu_bg.wasm"))?;
    println!("{}", out.display());
    Ok(())
}
