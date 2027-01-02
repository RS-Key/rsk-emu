// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn released_native_keys_can_upgrade_without_substituting_a_custom_build() {
    let exe = "ebdff543e3031dbf6da23f40d80fdd9a443cea86196947609a1d2a024c3cc5e2";
    let mut saved = json!({
        "revision": "1ed9e693f2f7b96016502a42ac807d67c5629ea7",
        "build_id": null, "requested_revision": null, "features": [],
        "source_hash": "7ef4d1704076517489b127b95219854d35dba39a01cd44026a0f94d7eca2a158",
        "artifacts": {"native": exe},
    });
    let mut current = json!({
        "source": "builtin", "backend": "native", "features": [],
        "sha256": "a".repeat(64), "source_hash": "b".repeat(64),
        "version": "0.1.3", "worker": {"protocol": 1, "build_id": "builtin"},
    });
    for board in ["default", "waveshare-rp2350-touch-lcd-2.8"] {
        saved["board"] = json!(board);
        current["board"] = json!(board);
        assert!(compatible(&saved, "native", &current));
        assert!(!compatible(&saved, "picoem", &current));
        for id in [
            "a77bf871e65c63ba710ce125d5b1b680f06702989d42b63b9670f123023c6db3",
            "ec0b392a8e7f2c8d2da98af107502628c7ff3071e0dfe6012c2c1b130677132f",
        ] {
            let mut other = saved.clone();
            other["artifacts"]["native"] = json!(id);
            assert!(compatible(&other, "native", &current));
        }
        let mut windows = saved.clone();
        windows["artifacts"]["native"] =
            json!("b651bf9fbc71c96a022993c120ebca1ad86311dd76ecdc8dab502adbc3079ae9");
        assert!(!compatible(&windows, "native", &current));
        windows["source_hash"] =
            json!("c6ab69d24b15ca316f0923ebff288c81bf8018b24dd247b872bbcc6120fe57d9");
        assert!(compatible(&windows, "native", &current));
        windows["artifacts"]["native"] = json!(exe);
        assert!(!compatible(&windows, "native", &current));
    }
    for (field, value) in [
        ("board", json!("default")),
        ("revision", json!("dev")),
        ("source_hash", json!("c".repeat(64))),
        ("build_id", json!("custom")),
        ("requested_revision", json!("main")),
        ("artifacts", json!({"native":"d".repeat(64)})),
        ("artifacts", json!({"picoem":exe})),
    ] {
        let mut other = saved.clone();
        other[field] = value;
        assert!(!compatible(&other, "native", &current), "{field}");
    }
    for (field, value) in [
        ("source", json!("local")),
        ("sha256", Value::Null),
        ("source_hash", Value::Null),
        ("sha256", json!("invalid")),
        ("source_hash", json!("invalid")),
        ("version", json!("0.1.4")),
        ("backend", json!("picoem")),
        ("worker", json!({"protocol":2,"build_id":"builtin"})),
        ("worker", json!({"protocol":1,"build_id":"custom"})),
    ] {
        let mut other = current.clone();
        other[field] = value;
        assert!(!compatible(&saved, "native", &other), "{field}");
    }
    for (field, value) in [
        ("board", json!("unlisted")),
        ("features", json!(["strict-up"])),
    ] {
        let (mut a, mut b) = (saved.clone(), current.clone());
        a[field] = value.clone();
        b[field] = value;
        assert!(!compatible(&a, "native", &b), "{field}");
    }
}

#[test]
fn host_only_updates_preserve_the_builtin_device_but_do_not_substitute_builds() {
    let current = json!({"source":"builtin", "board":"default", "features":[],
        "sha256":"a".repeat(64), "source_hash":"b".repeat(64)});
    let saved = json!({"board":"default", "features":[], "source_hash":current["source_hash"],
        "artifacts":{"native":"c".repeat(64),"picoem":"c".repeat(64)}});
    assert!(compatible(&saved, "native", &current));
    assert!(!compatible(&saved, "picoem", &current));
    for (field, value) in [
        ("board", json!("display")),
        ("features", json!(["strict-up"])),
        ("source_hash", json!("d".repeat(64))),
        ("build_id", json!("pinned")),
        ("requested_revision", json!("dev")),
        ("artifacts", json!({})),
    ] {
        let mut other = saved.clone();
        other[field] = value;
        assert!(!compatible(&other, "native", &current), "{field}");
    }
    let mut custom = current;
    custom["source"] = json!("local");
    assert!(!compatible(&saved, "native", &custom));
    custom["sha256"] = saved["artifacts"]["native"].clone();
    assert!(compatible(&saved, "native", &custom));
}
