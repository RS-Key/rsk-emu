// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

#[test]
fn vendor_selection_is_per_device_and_never_used_for_raw() {
    let mut d = Draft {
        command: Ctap::Vendor,
        cbor: "A1 01 0F".into(),
        ..Draft::default()
    };
    for bcd in [None, Some(0)] {
        assert!(d.plan(bcd).is_err());
    }
    for (bcd, op) in [(0xc1a, 0x41), (0xc1b, 0x52), (0xffff, 0x52)] {
        let p = d.plan(Some(bcd)).unwrap();
        assert_eq!(p.frames[0], [op, 0xa1, 1, 15]);
    }
    d.family(Family::Raw);
    d.raw = "41 A1 01 0F".into();
    assert_eq!(d.plan(Some(0xc1b)).unwrap().frames[0], [0x41, 0xa1, 1, 15]);
    d.raw = "52 A1 01 03".into();
    let p = d.plan(None).unwrap();
    assert!(!p.public && p.confirm);
}

#[test]
fn malformed_input_never_reaches_a_structured_command() {
    for text in ["1", "0z", "☃", "-9", "0x01", "00 ff 03"] {
        assert!(bytes(text, 2).is_err());
    }
    let mut d = Draft {
        command: Ctap::Pin,
        ..Default::default()
    };
    for bad in ["", "A1 01", "A0 00", "42 FF FF"] {
        d.cbor = bad.into();
        assert!(d.plan(None).is_err());
    }
    d.family(Family::Raw);
    d.apdu = true;
    d.raw = "00 01 02".into();
    assert!(d.plan(None).is_err());
}

#[test]
fn card_plans_select_the_applet_and_require_confirmation_for_writes() {
    let mut d = Draft::default();
    for family in [Family::OpenPgp, Family::Piv, Family::Oath] {
        d.family(family);
        let plan = d.plan(None).unwrap();
        assert!(plan.apdu);
        assert_eq!(plan.frames.len(), 1);
        assert_eq!(plan.frames[0], select(family.aid().unwrap()).unwrap());
    }
    for op in [CardOp::Add, CardOp::Delete] {
        d.card = op;
        let p = d.plan(None).unwrap();
        assert_eq!(p.frames.len(), 2);
        assert!(p.confirm && !p.public);
    }
}
