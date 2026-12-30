// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[cfg(unix)]
#[test]
fn desktop_build_uses_the_tools_found_by_doctor() {
    use std::{env, os::unix::fs::PermissionsExt};
    const CHILD: &str = "RSK_TEST_DESKTOP_BIN";
    if let Some(expected) = env::var_os(CHILD) {
        let bin = PathBuf::from(expected);
        assert_eq!(Tool::find("cargo").unwrap().path, bin.join("cargo"));
        assert_eq!(Tool::find("rustc").unwrap().path, bin.join("rustc"));
        assert_eq!(
            inspect("cargo", &Tool::find("cargo").unwrap()).unwrap(),
            "cargo 1.99.0"
        );
        let key = crate::app::ui::defaults();
        let result = cargo(&key, bin.parent().unwrap(), "tree")
            .unwrap()
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"child compiler found\n");
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let first = root.join("Rust tools");
    let custom = root.join("Cargo Home/bin");
    let usual = root.join(".cargo/bin");
    for bin in [&first, &custom, &usual] {
        fs::create_dir_all(bin).unwrap();
        for (name, body) in [
            (
                "cargo",
                "if [ \"$1\" = --version ]; then echo 'cargo 1.99.0'; else exec rustc; fi",
            ),
            ("rustc", "echo 'child compiler found'"),
        ] {
            let file = bin.join(name);
            fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    for (path, home, expected) in [
        (first.as_path(), custom.parent().unwrap(), &first),
        (Path::new("relative"), custom.parent().unwrap(), &custom),
        (Path::new(""), Path::new("relative"), &usual),
    ] {
        let result = Command::new(env::current_exe().unwrap())
            .arg("desktop_build_uses_the_tools_found_by_doctor")
            .env(CHILD, expected)
            .env("HOME", root)
            .env("CARGO_HOME", home)
            .env_remove("RUSTC")
            .env("PATH", path)
            .status()
            .unwrap();
        assert!(result.success(), "expected {}", expected.display());
    }
}

#[test]
fn only_picoem_needs_the_trustzone_c_compiler() {
    assert!(tools(Backend::Picoem).contains(&"arm-none-eabi-gcc"));
    assert!(!tools(Backend::Native).contains(&"arm-none-eabi-gcc"));
}

#[cfg(unix)]
#[test]
fn a_version_banner_does_not_prove_the_c_frontend_works() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let gcc = tmp.path().join(build_env::ARM_GCC);
    std::fs::write(&gcc, "#!/bin/sh\n[ \"$1\" = --version ]\n").unwrap();
    std::fs::set_permissions(&gcc, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        Command::new(&gcc)
            .arg("--version")
            .status()
            .unwrap()
            .success()
    );
    let error = build_env::check_gateway(Command::new(&gcc)).unwrap_err();
    assert!(error.to_string().contains("cc1"));
}

#[test]
fn msvc_link_help_is_a_version_probe_only_for_the_linker() {
    let version = "Microsoft (R) Incremental Linker Version 14.44.35228.0";
    let help = format!("{version}\r\n  /OUT:filename\r\n");
    for code in [0, 1100] {
        assert_eq!(inspect_version("link", Some(code), &help).unwrap(), version);
    }
    assert!(inspect_version("link", Some(1100), "unrelated tool").is_err());
    assert!(inspect_version("link", Some(1100), version).is_err());
    assert!(inspect_version("link", Some(1), &help).is_err());
    assert!(inspect_version("link", None, &help).is_err());
    assert!(inspect_version("cc", Some(1100), &help).is_err());
}
