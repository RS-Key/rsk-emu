// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

mod firmware;
mod inputs;
mod worker;
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};
fn tagged_version(root: &std::path::Path) -> Option<String> {
    let git = root.join(".git");
    if !git.exists() {
        return None;
    }
    println!("cargo:rerun-if-changed={}", git.join("refs/tags").display());
    let tag = std::process::Command::new("git")
        .current_dir(root)
        .args(["describe", "--tags", "--exact-match", "--match", "v[0-9]*"])
        .output()
        .ok()?;
    tag.status.success().then_some(())?;
    Some(
        String::from_utf8(tag.stdout)
            .ok()?
            .trim()
            .strip_prefix('v')?
            .to_owned(),
    )
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(native_worker)");
    println!("cargo:rustc-env=RSK_HOST={}", env::var("TARGET").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Derive the PE timestamp and PDB identity from the image contents.
        println!("cargo:rustc-link-arg-bin=rsk-emu=/Brepro");
        println!("cargo:rustc-link-arg-bin=rsk-emu=/PDBALTPATH:%_PDB%");
    }
    println!("cargo:rerun-if-env-changed=RSK_RELEASE_VERSION");
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let version = env::var("RSK_RELEASE_VERSION")
        .ok()
        .or_else(|| tagged_version(&source))
        .unwrap_or_else(|| "0.0.0-dev".to_owned());
    let numbers = version.strip_suffix("-dev").unwrap_or(&version);
    assert!(
        numbers.split('.').count() == 3
            && numbers
                .split('.')
                .all(|v| { v.parse::<u32>().is_ok_and(|n| n.to_string() == v) }),
        "expected X.Y.Z release version"
    );
    println!("cargo:rustc-env=RSK_RELEASE_VERSION={version}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = firmware::resolve();
    let compose = root.join("scripts/build/compose.rs");
    println!("cargo:rerun-if-changed={}", compose.display());
    fs::write(
        out.join("composition.rs"),
        format!("#[path = {compose:?}] mod compose;\n"),
    )
    .unwrap();
    let worker = out.join("worker.zip");
    worker::pack(&source, &worker).expect("pack Native sources");
    let bytes = fs::read(worker).unwrap();
    println!(
        "cargo:rustc-env=RSK_WORKER_HASH={:x}",
        Sha256::digest(&bytes)
    );
    for item in inputs::ROOTS {
        println!("cargo:rerun-if-changed={}", root.join(item).display());
    }
    let sources = out.join("source.zip");
    inputs::pack(&root, &sources, &bytes).expect("pack device sources");
    println!(
        "cargo:rustc-env=RSK_INPUT_HASH={:x}",
        Sha256::digest(fs::read(sources).unwrap())
    );
    println!("cargo:rerun-if-env-changed=RSK_SOURCE_REVISION");
    let emulator = env::var("RSK_SOURCE_REVISION").unwrap_or_else(|_| revision(&source));
    println!("cargo:rustc-env=RSK_SOURCE_REVISION={emulator}");
    println!("cargo:rerun-if-env-changed=RSK_FIRMWARE_REVISION");
    let firmware_revision = if root.join(".git").exists() {
        revision(&root)
    } else {
        env::var("RSK_FIRMWARE_REVISION").unwrap_or_else(|_| "unknown".into())
    };
    println!("cargo:rustc-env=RSK_FIRMWARE_REVISION={firmware_revision}");
    println!("cargo:rerun-if-env-changed=RSK_EMU_RESOURCE_HASH");
    for name in ["RSK_EMU_ELF", "RSK_EMU_DISPLAY_ELF", "RSK_EMU_ROM"] {
        println!("cargo:rerun-if-env-changed={name}");
        let dest = out.join(name);
        if dest.exists() {
            fs::remove_file(&dest).expect("replace previous packed resource");
        }
        if let Some(src) = env::var_os(name) {
            println!("cargo:rerun-if-changed={}", PathBuf::from(&src).display());
            fs::write(dest, fs::read(src).expect("read firmware resource"))
                .expect("pack firmware resource");
        } else {
            fs::write(dest, []).unwrap()
        }
    }
}

fn revision(root: &std::path::Path) -> String {
    if !root.join(".git").exists() {
        return "unknown".into();
    }
    for args in [
        ["rev-parse", "--git-path", "HEAD"],
        ["rev-parse", "--git-path", "packed-refs"],
        ["rev-parse", "--git-path", "refs/heads"],
    ] {
        if let Ok(out) = std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            && out.status.success()
        {
            let path = root.join(String::from_utf8_lossy(&out.stdout).trim());
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    std::process::Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}
