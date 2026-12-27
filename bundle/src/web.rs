// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Assemble the static browser application without a platform shell.

use super::{capture, cargo};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const TARGET: &str = "wasm32-unknown-unknown";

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
    let version = capture(Command::new("wasm-bindgen").arg("--version"))?;
    let manifest = fs::read_to_string("web/Cargo.toml")?;
    let tool = version
        .split_whitespace()
        .nth(1)
        .context("unknown wasm-bindgen version")?;
    ensure!(
        manifest
            .lines()
            .any(|line| line == format!("wasm-bindgen = \"={tool}\"")),
        "install wasm-bindgen-cli at the exact version in web/Cargo.toml"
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
            .status()?
            .success(),
        "web compilation failed"
    );
    fs::create_dir_all(&stage)?;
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
            .status()?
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
            .status()?
            .success(),
        "wasm-opt failed"
    );
    fs::create_dir_all(&out)?;
    for item in fs::read_dir("web/static")? {
        let item = item?;
        ensure!(item.file_type()?.is_file(), "unexpected web asset");
        fs::copy(item.path(), out.join(item.file_name()))?;
    }
    fs::copy("packaging/rsk-emu.svg", out.join("icon.svg"))?;
    fs::copy(rom.join("bootrom-combined.bin"), out.join("bootrom.bin"))?;
    fs::copy(rom.join("LICENSE.TXT"), out.join("bootrom-LICENSE.txt"))?;
    fs::copy("LICENSE", out.join("LICENSE.txt"))?;
    fs::copy(stage.join("rsk_emu.js"), out.join("rsk_emu.js"))?;
    fs::copy(optimized, out.join("rsk_emu_bg.wasm"))?;
    println!("{}", out.display());
    Ok(())
}
