// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Assemble the static browser application without a platform shell.

use super::{capture, cargo};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const TARGET: &str = "wasm32-unknown-unknown";

// CI supplies its own build from the pinned firmware checkout.
fn display_image(stage: &Path) -> Result<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("RSK_EMU_DISPLAY_UF2") {
        return Ok(path.into());
    }
    const URL: &str =
        "https://github.com/RS-Key/RS-Key/releases/download/v0.5.0/rs-key-v0.5.0-display.uf2";
    const SHA256: &str = "4efa599dcce96d2fa47cebceee0e1aa18129c8064a1e655fb8e0de8915a4bf10";
    let image = stage.join("rs-key-v0.5.0-display.uf2");
    if !image.is_file() || super::digest(&image)? != SHA256 {
        ensure!(
            Command::new("curl")
                .args([
                    "--fail",
                    "--location",
                    "--proto",
                    "=https",
                    "--max-filesize",
                    "2937344",
                    "--output"
                ])
                .arg(&image)
                .arg(URL)
                .status()
                .context("install curl or set RSK_EMU_DISPLAY_UF2")?
                .success(),
            "cannot download the display UF2, set RSK_EMU_DISPLAY_UF2 for an offline build"
        );
        ensure!(
            super::digest(&image)? == SHA256,
            "display UF2 checksum mismatch"
        );
    }
    Ok(image)
}

pub fn build(project: &Path, rom: &Path, desktop: bool) -> Result<()> {
    let target = project.join("target/web-build");
    let stage = target.join(if desktop { "desktop" } else { "page" });
    let out = project.join(if desktop {
        "target/web-desktop"
    } else {
        "target/web"
    });
    ensure!(
        !out.exists()
            || out.join("rsk_emu_bg.wasm").is_file()
            || fs::read_dir(&out)?.next().is_none(),
        "{} contains unrelated files",
        out.display()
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
    let mut build = cargo("build");
    if desktop {
        build.args(["--features", "desktop"]);
    }
    ensure!(
        build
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
        if desktop
            && matches!(
                item.file_name().to_str(),
                Some("app.js" | "index.html" | "style.css" | "worker.js")
            )
        {
            continue;
        }
        fs::copy(item.path(), out.join(item.file_name()))?;
    }
    if desktop {
        fs::copy(display_image(&stage)?, out.join("display.uf2")).context("bundle display UF2")?;
        for name in [
            "index.html",
            "desktop.js",
            "library.js",
            "engine.js",
            "firmware.js",
            "demo.js",
        ] {
            fs::copy(project.join("web/desktop").join(name), out.join(name))?;
        }
        for name in ["geist-LICENSE.txt", "geist-mono-LICENSE.txt"] {
            fs::copy(project.join("src/app/ui/assets").join(name), out.join(name))?;
        }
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
