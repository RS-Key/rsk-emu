// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn previous_image_at_the_same_path_cannot_pass_as_the_selected_build() {
    let binary = b"header-old-elf-footer";
    verify_embedded(binary, b"old-elf", "button").unwrap();
    let error = verify_embedded(binary, b"new-elf", "button").unwrap_err();
    assert!(error.to_string().contains("expected button"));
    assert!(verify_embedded(binary, b"", "button").is_err());
}

#[test]
fn target_flags_preserve_a_checkout_path_as_one_value() {
    let path = Path::new("source tree with spaces");
    let config = remap(ARM, path).unwrap();
    let value = config
        .strip_prefix("target.thumbv8m.main-none-eabihf.rustflags=")
        .unwrap();
    let flags: [String; 2] = serde_json::from_str(value).unwrap();
    assert!(flags[0].ends_with("=/cargo"));
    assert_eq!(
        flags[1],
        "--remap-path-prefix=source tree with spaces=/source"
    );
}
