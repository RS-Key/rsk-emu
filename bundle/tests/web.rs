// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Diagnose missing tools before fetching dependencies or compiling the page.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn web_names_the_missing_executable_and_how_to_install_it() {
    let dir = std::env::temp_dir().join(format!("emu-web-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("bundle")).unwrap();
    fs::write(dir.join("bundle/Cargo.toml"), "").unwrap();
    fs::create_dir(dir.join("web")).unwrap();
    fs::write(
        dir.join("web/Cargo.toml"),
        include_str!("../../web/Cargo.toml"),
    )
    .unwrap();
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rsk-emu-builder"))
            .arg("web")
            .current_dir(&dir)
            .env("PATH", &dir)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!dir.join("target").exists());
        String::from_utf8(output.stderr).unwrap()
    };
    let bindgen = run();
    let version = include_str!("../../web/Cargo.toml")
        .lines()
        .find_map(|s| s.strip_prefix("wasm-bindgen = \"="))
        .unwrap()
        .trim_end_matches('"');
    let executable = dir.join("wasm-bindgen");
    fs::write(
        &executable,
        format!("#!/bin/sh\necho wasm-bindgen {version}\n"),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let binaryen = run();
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        binaryen.contains("wasm-opt") && binaryen.contains("Binaryen"),
        "{binaryen}"
    );
    assert!(
        bindgen.contains("wasm-bindgen-cli") && bindgen.contains(version),
        "{bindgen}"
    );
}
