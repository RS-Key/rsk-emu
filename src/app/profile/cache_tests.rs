// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn conformance_dependencies_come_from_the_applet_and_trace_is_not_a_device_feature() {
    let features = effective(&["ea-conformance-rpid".to_string()]).unwrap();
    assert_eq!(
        features,
        ["ea-conformance-rpid", "fido-conformance", "strict-up"]
    );
    assert!(effective(&["security-trace".to_string()]).is_err());
    assert!(effective(&["raw-sdl".to_string()]).is_err());
}

#[test]
fn a_damaged_cache_entry_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let plan = json!({"target":"test"});
    let id = hash(&plan);
    let entry = root.path().join(&id);
    store::private(&entry).unwrap();
    let artifact = entry.join(artifact_name());
    fs::write(&artifact, "one").unwrap();
    File::create_new(entry.join("lease")).unwrap();
    let manifest = json!({"plan":plan,"build_id":id,"sha256":digest(&artifact).unwrap()});
    fs::write(entry.join("manifest.json"), manifest.to_string()).unwrap();
    fs::write(entry.join("checksum"), hash(&manifest)).unwrap();
    assert_eq!(checked(&entry).unwrap().path, artifact);
    fs::write(&artifact, "two").unwrap();
    assert!(checked(&entry).is_err());
    fs::write(&artifact, "one").unwrap();
    fs::write(entry.join("manifest.json"), "{}").unwrap();
    assert!(checked(&entry).is_err());
}

#[test]
fn refs_are_data_and_cannot_override_git_options() {
    for name in ["main", "v0.5.0", "feature/usb", "238fade"] {
        source::validate(name).unwrap();
    }
    for name in [
        "--help",
        "./file",
        "x..y",
        "main:tag",
        "a b",
        "a~1",
        "https://example.invalid",
        "",
    ] {
        assert!(source::validate(name).is_err())
    }
}

#[test]
fn moving_a_branch_preserves_the_original_profile_for_an_exact_build() {
    let root = tempfile::tempdir().unwrap();
    let cli = Cli::try_parse_from(["rsk-emu", "start", "--cache", root.path().to_str().unwrap()])
        .unwrap();
    let Some(Cmd::Start(key)) = cli.cmd else {
        panic!("start")
    };
    store::private(&root.path().join("sources")).unwrap();
    let mut src = source::Sources {
        dir: tempfile::tempdir().unwrap(),
        hash: "a".repeat(64),
        origin: "local",
        revision: "1".repeat(40),
        modified: Some(false),
    };
    let original = json!({"revision":src.revision,"source_hash":src.hash});
    pin(&key, "dev", &src).unwrap();
    src.revision = "2".repeat(40);
    src.hash = "b".repeat(64);
    pin(&key, "dev", &src).unwrap();
    assert_eq!(
        source_reference(&key, "dev").unwrap()["revision"],
        src.revision
    );
    assert_eq!(
        pinned_revision(&key, "dev", &original).unwrap(),
        original["revision"]
    );
    assert!(pinned_revision(&key, "main", &original).is_err());
}

#[test]
fn branch_build_can_be_reselected_offline_by_its_resolved_commit() {
    let dir = tempfile::tempdir().unwrap();
    let cli =
        Cli::try_parse_from(["rsk-emu", "start", "--cache", dir.path().to_str().unwrap()]).unwrap();
    let Some(Cmd::Start(key)) = cli.cmd else {
        panic!("start")
    };
    store::private(&dir.path().join("sources")).unwrap();
    let mut src = source::Sources {
        dir: tempfile::tempdir().unwrap(),
        hash: "a".repeat(64),
        origin: "official",
        revision: "b".repeat(40),
        modified: Some(false),
    };
    pin(&key, "dev", &src).unwrap();
    let revision = src.revision.clone();
    src.revision = "c".repeat(40);
    src.hash = "d".repeat(64);
    pin(&key, "dev", &src).unwrap();
    assert_eq!(
        source_reference(&key, &revision).unwrap()["source_hash"],
        "a".repeat(64)
    );
    src.origin = "local";
    src.modified = Some(true);
    src.revision = revision.clone();
    pin(&key, "dev", &src).unwrap();
    pin(&key, &revision, &src).unwrap();
    assert_eq!(
        source_reference(&key, &revision).unwrap()["source_hash"],
        "a".repeat(64)
    );
}

#[test]
fn firmware_before_native_support_uses_its_own_picoem_features() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["firmware", "crates/rsk-fido"] {
        let project = dir.path().join(path);
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("Cargo.toml"),
            "[features]\nno-touch=[]\nstrict-up=[]\nalways-uv=['strict-up']\n",
        )
        .unwrap();
    }
    assert!(
        checkout(dir.path(), Backend::Native)
            .unwrap_err()
            .to_string()
            .contains("Native worker")
    );
    assert!(checkout(dir.path(), Backend::Picoem).is_err());
    let ns = dir.path().join("firmware/trustzone/nonsecure");
    fs::create_dir_all(&ns).unwrap();
    fs::write(ns.join("Cargo.toml"), "").unwrap();
    let map = checkout(dir.path(), Backend::Picoem).unwrap();
    assert_eq!(map["always-uv"], ["always-uv", "strict-up"]);
    assert!(!map.contains_key("no-touch"));
    assert!(!map.contains_key("strong-pin"));
}

#[test]
fn doctor_reads_feature_dependencies_from_the_selected_checkout() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["tools/emu/native", "firmware", "crates/rsk-fido"] {
        let project = dir.path().join(path);
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("Cargo.toml"),
            "[features]\ncustom = ['base']\nbase = []\n",
        )
        .unwrap();
    }
    let cli =
        Cli::try_parse_from(["rsk-emu", "start", "--export-only", "--features", "custom"]).unwrap();
    let Some(Cmd::Start(key)) = cli.cmd else {
        panic!("start")
    };
    let (result, _) = doctor::check(&key, Some(dir.path()), false);
    let native = &result["backends"]["native"];
    assert_eq!(
        native["available_features"]["custom"],
        json!(["base", "custom"])
    );
    assert!(native["available_features"].get("strict-up").is_none());
    assert_eq!(native["run_ready"], false);
    assert!(
        !native["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["code"] == "incompatible")
    );
}

#[test]
fn modern_firmware_uses_the_installed_worker_even_if_an_old_one_is_present() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["firmware", "crates/rsk-fido", "crates/rsk-ui"] {
        let project = dir.path().join(path);
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("Cargo.toml"),
            "[features]\nstd=[]\nstrict-up=[]\n",
        )
        .unwrap();
    }
    let modern = checkout(dir.path(), Backend::Native).unwrap();
    assert!(modern.contains_key("strict-up"));
    let old = dir.path().join("tools/emu/native");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("Cargo.toml"), "invalid manifest").unwrap();
    assert_eq!(checkout(dir.path(), Backend::Native).unwrap(), modern);
}

#[test]
fn bundled_sources_contain_the_exact_worker_without_the_desktop() {
    let cli = Cli::try_parse_from(["rsk-emu", "start", "--export-only"]).unwrap();
    let Some(Cmd::Start(mut key)) = cli.cmd else {
        panic!("start")
    };
    let dir = tempfile::tempdir().unwrap();
    key.cache = Some(dir.path().join("cache"));
    let src = source::obtain(&key, None, None).unwrap();
    let tree = src.dir.path();
    assert_eq!(
        fs::read_to_string(tree.join("worker/source.sha256")).unwrap(),
        env!("RSK_WORKER_HASH")
    );
    assert_eq!(worker_manifest(tree), "worker/native/Cargo.toml");
    assert!(tree.join(worker_manifest(tree)).is_file());
    let winit = tree.join("worker/third_party/winit");
    for file in [
        "Cargo.toml",
        "LICENSE",
        "src/lib.rs",
        "src/changelog/v0.30.md",
        "src/platform_impl/web/web_sys/worker.min.js",
    ] {
        assert!(winit.join(file).is_file(), "{file}");
    }
    assert!(tree.join("third_party/ibm-plex/font_data.rs").is_file());
    for name in [
        "tools/emu",
        "worker/src/app",
        "worker/src/image",
        "target",
        ".git",
    ] {
        assert!(!tree.join(name).exists(), "{name}");
    }
}
