// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn only_unlocked_marked_stores_in_the_private_directory_are_removed() {
    let root = temporary().tempdir().unwrap();
    let make = |name: &str| {
        let dir = root.path().join(name);
        let guard = lock(&dir).unwrap();
        File::create_new(dir.join(MARKER)).unwrap();
        File::create_new(dir.join("native.store")).unwrap();
        (dir, guard)
    };
    let (active, guard) = make("rsk-active");
    let (stale, _) = make("rsk-copy-stale");
    let (unknown, _) = make("rsk-old");
    fs::remove_file(unknown.join(MARKER)).unwrap();
    let (other, _) = make("saved");
    let (extra, _) = make("rsk-extra");
    fs::create_dir(extra.join("unexpected")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&other, root.path().join("rsk-link")).unwrap();
    sweep(root.path()).unwrap();
    assert!(!stale.exists());
    for dir in [&active, &unknown, &other, &extra] {
        assert!(dir.join("native.store").exists());
    }
    drop(guard);
    sweep(root.path()).unwrap();
    assert!(!active.exists());
    assert!(other.join("native.store").exists());
}
