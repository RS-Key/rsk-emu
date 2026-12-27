// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Locate the selected firmware without inspecting Cargo's cache layout.
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn checkout() -> PathBuf {
    let mut cargo = Command::new(env::var_os("CARGO").unwrap());
    cargo
        .args([
            "metadata",
            "--format-version",
            "1",
            // Metadata also needs locked test dependencies missing from a cold build.
            // The offline builder sets CARGO_NET_OFFLINE for child Cargo processes.
            "--locked",
            "--filter-platform",
        ])
        .arg(env::var("TARGET").unwrap());
    // Cargo doesn't forward --config to a child process.
    if let Some(config) = env::var_os("RSK_EMU_CONFIG") {
        println!("cargo:rerun-if-changed={}", Path::new(&config).display());
        cargo.arg("--config").arg(config);
    }
    let result = cargo.output().expect("read locked Cargo metadata");
    assert!(
        result.status.success(),
        "Cargo metadata: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let graph: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let packages = graph["packages"].as_array().unwrap();
    let phy = packages
        .iter()
        .find(|p| p["name"] == "rsk-phy")
        .expect("missing rsk-phy");
    let root = Path::new(phy["manifest_path"].as_str().unwrap())
        .ancestors()
        .nth(3)
        .unwrap();
    for package in packages {
        let name = package["name"].as_str().unwrap();
        let dir = match name {
            "rsk-emu" | "rsk-native" | "rsk-emu-chip" => continue,
            "crypto-bigint" | "p256" | "p384" | "sequential-storage" => "third_party",
            _ if name.starts_with("rsk-") => "crates",
            _ => continue,
        };
        let path = Path::new(package["manifest_path"].as_str().unwrap());
        assert_eq!(
            path,
            root.join(dir).join(name).join("Cargo.toml"),
            "mixed firmware sources for {name}, check the local Cargo overrides"
        );
    }
    root.to_owned()
}

pub fn resolve() -> PathBuf {
    println!("cargo:rerun-if-env-changed=RSK_EMU_CONFIG");
    println!("cargo:rerun-if-env-changed=RSK_WORKER_FIRMWARE");
    // Only the unpacked worker has a private firmware tree and no desktop workspace.
    let root = if env::var_os("RSK_BUILD_ID").is_some() && env!("CARGO_PKG_NAME") == "rsk-native" {
        env::var_os("RSK_WORKER_FIRMWARE")
            .map(PathBuf::from)
            .unwrap_or_else(checkout)
    } else {
        checkout()
    };
    let main = root.join("firmware/src/main.rs");
    assert!(main.is_file(), "missing {}", main.display());
    println!("cargo:rerun-if-changed={}", main.display());
    println!("cargo:rustc-env=RSK_FIRMWARE_ROOT={}", root.display());
    root
}
