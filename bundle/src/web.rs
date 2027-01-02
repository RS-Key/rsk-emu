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

// Pinned release inputs for a standalone site. A source build can fetch the same
// files on first use, with the same length and SHA-256 checks in the worker.
fn firmware(out: &Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    let directory = std::env::var_os("RSK_EMU_WEB_FIRMWARE").map(std::path::PathBuf::from);
    let tag = "v0.5.3";
    let mut files = serde_json::Map::new();
    for (board, id, size, sha256) in [
        (
            "display",
            987636570u64,
            3257856u64,
            "fd67cc53ef7d99405d4874d5de9c3046de5b99527b532426e34d2a82c492fcc8",
        ),
        (
            "default",
            987636550u64,
            2119168u64,
            "d93c146790eb5f12fa4d46ee61ca20f10ba33c3bd4f46485fce0602d2b4ab8be",
        ),
        (
            "token2-pico",
            987636742u64,
            2119168u64,
            "3800f04f481040d9086d7b34a5b86eed444ceaa04c3ad50f1f54ffee759ea2b0",
        ),
    ] {
        let name = format!("rs-key-{tag}-{board}.uf2");
        if let Some(dir) = &directory {
            let from = dir.join(&name);
            let image = fs::read(&from).with_context(|| format!("read {}", from.display()))?;
            ensure!(
                image.len() as u64 == size && format!("{:x}", Sha256::digest(&image)) == sha256,
                "wrong release image for {name}"
            );
            fs::write(out.join(&name), image)?;
        }
        files.insert(board.to_owned(),serde_json::json!({"tag":tag,"name":name,"id":id,"size":size,"sha256":sha256,"bundled":directory.is_some()}));
    }
    fs::write(out.join("firmware.json"), serde_json::to_vec(&files)?)?;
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
    let modules = [
        ("rsk_emu_web.wasm", "rsk_emu"),
        ("emulator.wasm", "emulator"),
    ];
    for (input, name) in modules {
        bindings(&target, &stage, input, name)?;
    }
    fs::create_dir_all(&out).context("create target/web")?;
    for item in fs::read_dir("web/static").context("read web/static")? {
        let item = item?;
        ensure!(item.file_type()?.is_file(), "unexpected web asset");
        copy(item.path(), out.join(item.file_name()))?;
    }
    firmware(&out)?;
    copy("packaging/rsk-emu.svg", out.join("icon.svg"))?;
    copy(rom.join("bootrom-combined.bin"), out.join("bootrom.bin"))?;
    copy(rom.join("LICENSE.TXT"), out.join("bootrom-LICENSE.txt"))?;
    copy("LICENSE", out.join("LICENSE.txt"))?;
    for (_, name) in modules {
        let js = format!("{name}.js");
        copy(stage.join(&js), out.join(js))?;
        copy(
            stage.join(format!("{name}.opt.wasm")),
            out.join(format!("{name}_bg.wasm")),
        )?;
    }
    println!("{}", out.display());
    Ok(())
}

fn bindings(target: &Path, stage: &Path, input: &str, name: &str) -> Result<()> {
    let js = format!("{name}.js");
    let raw = format!("{name}_bg.wasm");
    let optimized = format!("{name}.opt.wasm");
    for name in [&js, &raw, &optimized] {
        let path = stage.join(name);
        if path.try_exists()? {
            fs::remove_file(&path).with_context(|| format!("clear {}", path.display()))?;
        }
    }
    let wasm = target.join(TARGET).join("release").join(input);
    ensure!(
        Command::new("wasm-bindgen")
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-name",
                name,
                "--out-dir"
            ])
            .arg(stage)
            .arg(wasm)
            .status()
            .context("run wasm-bindgen")?
            .success(),
        "wasm-bindgen failed on {input}"
    );
    let optimized = stage.join(optimized);
    ensure!(
        Command::new("wasm-opt")
            .arg("-O3")
            .arg(stage.join(raw))
            .arg("-o")
            .arg(&optimized)
            .status()
            .context("run wasm-opt")?
            .success(),
        "wasm-opt failed on {name}"
    );
    Ok(())
}
