// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn previous_build_requires_a_matching_file_and_never_replaces_a_pin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("images")).unwrap();
    for (backend, display, path) in [
        (
            Backend::Native,
            false,
            root.join(format!("rsk-emu{}", std::env::consts::EXE_SUFFIX)),
        ),
        (Backend::Picoem, false, root.join("images/button.elf")),
        (Backend::Picoem, true, root.join("images/display.elf")),
    ] {
        fs::write(&path, "trusted fixture").unwrap();
        let now = json!({"source":"builtin", "board":"test", "features":[], "sha256":"new"});
        let mut saved = json!({"board":"test", "features":[], "artifacts":{(backend.name()):digest(&path).unwrap()}});
        let pick = |record: &Value| select(root, backend, display, record, &now);
        assert_eq!(pick(&saved).unwrap().as_ref(), Some(&path));
        fs::write(&path, "changed").unwrap();
        assert!(pick(&saved).is_err());
        saved["build_id"] = json!("pinned");
        assert!(pick(&saved).unwrap().is_none());
        saved["build_id"] = Value::Null;
        saved["board"] = json!("other");
        assert!(pick(&saved).unwrap().is_none());
    }
}
