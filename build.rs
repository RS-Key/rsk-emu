// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

mod firmware;
mod inputs;
mod worker;
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn windows_icon() {
    println!("cargo:rerun-if-changed=packaging/icon.rc");
    println!("cargo:rerun-if-changed=packaging/rsk-emu.ico");
    let res = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.res");
    #[cfg(windows)]
    let compiler = find_msvc_tools::find_windows_sdk(&env::var("CARGO_CFG_TARGET_ARCH").unwrap())
        .and_then(|sdk| {
            sdk.path()
                .map(|dir| dir.join("rc.exe"))
                .find(|path| path.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    #[cfg(not(windows))]
    let compiler = "llvm-rc";
    let rc = std::process::Command::new(compiler)
        .current_dir("packaging")
        .arg("/fo")
        .arg(&res)
        .arg("icon.rc")
        .status()
        .expect("run the Windows SDK resource compiler");
    assert!(rc.success(), "failed to compile the Windows icon");
    for bin in ["rsk-emu", "rsk-emu-gui"] {
        println!("cargo:rustc-link-arg-bin={bin}={}", res.display());
        println!("cargo:rustc-link-arg-bin={bin}=/Brepro");
        println!("cargo:rustc-link-arg-bin={bin}=/PDBALTPATH:%_PDB%");
    }
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(native_worker)");
    println!("cargo:rustc-env=RSK_HOST={}", env::var("TARGET").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        windows_icon();
    }
    println!("cargo:rerun-if-env-changed=RSK_RELEASE_VERSION");
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let version =
        env::var("RSK_RELEASE_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    assert!(
        version.split('.').count() == 3
            && version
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
