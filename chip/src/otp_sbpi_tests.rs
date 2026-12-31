// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
const START: u32 = 0x603a_0100;
const STOP: u32 = 0x603a_0200;
const STATUS: u32 = 0x503a_bf00;
fn fixture() -> OtpCtrl {
    OtpCtrl(Arc::new(Mutex::new(OtpCore::new(
        factory_rows(*b"sim-only"),
        Arc::new(Mutex::new(Vec::new())),
    ))))
}
fn issue(ctrl: &mut OtpCtrl, inst: u32) {
    let c = &mut MmioCtx::default();
    ctrl.write(0x100, inst, 4, 0, c);
    ctrl.tick(16, c);
    assert_ne!(ctrl.read(0x124, 4, c) & 16, 0);
    ctrl.write(0x124, 16, 4, 0, c);
}
fn prepare(ctrl: &mut OtpCtrl, row: u32, data: u32) {
    let c = &mut MmioCtx::default();
    ctrl.write(0x128, 0, 4, 0, c);
    for (target, setup) in [
        (2, [1, 0x48, 0x29, 4, 0, 0, 31, 1, 8, 0, 1, 0, 0, 0]),
        (
            0x3a,
            [
                1, 0x48, 0x13, 0xdb, 0x8f, 0x47, 0x81, 0x4b, 0x12, 0xe, 0x5d, 2, 10, 0,
            ],
        ),
    ] {
        for (reg, byte) in (0x30..).zip(setup) {
            issue(
                ctrl,
                0x7000_0000 | (target << 16) | ((0xc0 + reg) << 8) | byte,
            );
        }
    }
    issue(ctrl, 0x703a_ff0a);
    for (reg, byte) in [
        (0x3c, row),
        (0x3d, row >> 8),
        (0, data),
        (1, data >> 8),
        (0x20, data >> 16),
    ] {
        issue(ctrl, 0x7002_c000 | (reg << 8) | (byte & 255));
    }
}
#[test]
fn locked_page_rejects_program_at_device_boundary() {
    let mut ctrl = fixture();
    ctrl.write(12, 1, 4, 0, &mut MmioCtx::default());
    prepare(&mut ctrl, 192, 0xa5);
    issue(&mut ctrl, START);
    ctrl.tick(1000, &mut MmioCtx::default());
    let otp = ctrl.0.lock().unwrap();
    assert_eq!(otp.rows[192], 0, "protected page changed");
    assert!(otp.burns.is_empty());
}
#[test]
fn ns_read_cannot_consume_sbpi_response() {
    let mut ctrl = fixture();
    prepare(&mut ctrl, 192, 0xa5);
    issue(&mut ctrl, 0x5002_8000);
    let mut ns = MmioCtx::default();
    ns.nonsecure = true;
    assert_eq!(ctrl.read(0x114, 4, &mut ns), 0);
    assert!(ns.faulted());
    assert_eq!(ctrl.read(0x114, 4, &mut MmioCtx::default()), 0xa5);
}

#[test]
fn bridge_busy_miss_read_clear_w1c_and_pulse_boundaries() {
    let mut ctrl = fixture();
    let c = &mut MmioCtx::default();
    ctrl.write(0x100, START, 4, 0, c);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x111, 0x100);
    ctrl.write(0x124, 0x100, 4, 0, c);
    prepare(&mut ctrl, 192, 0xa54321);
    ctrl.write(0x100, START, 4, 0, c);
    ctrl.tick(15, c);
    ctrl.write(0x100, STOP, 4, 0, c);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x111, 0x100);
    ctrl.tick(1, c);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x111, 0x110);
    ctrl.write(0x124, 0x110, 4, 0, c);
    issue(&mut ctrl, STATUS);
    assert_eq!(ctrl.read(0x114, 4, c), 128);
    assert_eq!(ctrl.read(0x114, 4, c), 0);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x111, 1);
    ctrl.write(0x124, 1, 4, 0, c);
    ctrl.write(0x168, 1, 4, 0, c);
    ctrl.tick(495, c);
    assert_eq!(ctrl.0.lock().unwrap().rows[192], 0);
    assert_eq!(c.raise_irqs, 0);
    ctrl.tick(1, c);
    assert_eq!(ctrl.0.lock().unwrap().rows[192], 0xa54321);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x1111, 0);
    assert_eq!(c.raise_irqs, 1 << 38);
    issue(&mut ctrl, STATUS);
    assert_eq!(ctrl.read(0x114, 4, c), 0);
    issue(&mut ctrl, STOP);
    assert_eq!(ctrl.read(0x170, 4, c), 0);
    assert_eq!(ctrl.read(0x124, 4, c) & 0x1000, 0x1000);
}
#[test]
fn lock_at_commit_early_stop_and_dctrl_cancel_prevent_burn() {
    for mode in 0..3 {
        let c = &mut MmioCtx::default();
        let mut ctrl = fixture();
        prepare(&mut ctrl, 192, 0xa5);
        issue(&mut ctrl, START);
        ctrl.tick(450, c);
        match mode {
            0 => ctrl.write(12, 1, 4, 0, c),
            1 => issue(&mut ctrl, STOP),
            _ => ctrl.write(0x128, 1, 4, 0, c),
        }
        ctrl.tick(1000, c);
        assert!(ctrl.0.lock().unwrap().burns.is_empty());
        assert_eq!(ctrl.read(0x164, 4, c) & 2, 2);
        ctrl.write(0x164, 2, 4, 0, c);
        assert_eq!(ctrl.read(0x164, 4, c) & 2, 0);
    }
}
#[test]
fn unsupported_mode_or_out_of_range_never_wraps_to_a_valid_row() {
    let mut ctrl = fixture();
    let c = &mut MmioCtx::default();
    for row in [0x10c0, 0xc0] {
        prepare(&mut ctrl, row, 0xff);
        if row == 0xc0 {
            issue(&mut ctrl, 0x7002_fa00);
        }
        issue(&mut ctrl, START);
        ctrl.tick(512, c);
        assert_eq!(ctrl.read(0x164, 4, c) & 2, 2);
        ctrl.write(0x164, 2, 4, 0, c);
    }
    assert!(ctrl.0.lock().unwrap().burns.is_empty());
}
#[test]
fn faults_are_single_use_and_reprogramming_cannot_erase_old_bits() {
    for (fault, expected) in [
        (Fault::DropWrite, 0),
        (Fault::Partial(0x0f), 5),
        (Fault::GuardedRead, 0xa5),
        (Fault::StuckBusy, 0),
    ] {
        let mut ctrl = fixture();
        let c = &mut MmioCtx::default();
        ctrl.0.lock().unwrap().arm_fault(192, fault).unwrap();
        prepare(&mut ctrl, 192, 0xa5);
        issue(&mut ctrl, START);
        ctrl.tick(1024, c);
        assert_eq!(ctrl.0.lock().unwrap().rows[192], expected);
        issue(&mut ctrl, STATUS);
        assert_eq!(ctrl.read(0x114, 4, c) == 128, fault == Fault::StuckBusy);
        issue(&mut ctrl, STOP);
        ctrl.write(0x128, 1, 4, 0, c);
        let mut data = OtpData(ctrl.0.clone());
        let addr = 0xc000 + 192 * 4;
        data.read(addr, 4, c);
        assert_eq!(c.faulted(), fault == Fault::GuardedRead);
        assert_eq!(data.read(addr, 4, &mut MmioCtx::default()), expected);
        prepare(&mut ctrl, 192, 0x80);
        issue(&mut ctrl, START);
        ctrl.tick(512, c);
        assert_eq!(ctrl.0.lock().unwrap().rows[192], expected | 0x80);
    }
}
#[test]
fn multi_byte_payload_is_snapshotted_at_issue_and_does_not_wrap() {
    let mut ctrl = fixture();
    let c = &mut MmioCtx::default();
    ctrl.write(0x128, 0, 4, 0, c);
    ctrl.write(0x104, 0x0102_0304, 4, 0, c);
    ctrl.write(0x100, 0x7302_c000, 4, 0, c);
    ctrl.write(0x104, 0x0506_0708, 4, 0, c);
    ctrl.tick(16, c);
    issue(&mut ctrl, 0x5302_8000);
    assert_eq!(ctrl.read(0x114, 4, c), 0x0102_0304);
    issue(&mut ctrl, 0x7302_ff00);
    assert_eq!(ctrl.read(0x164, 4, c) & 2, 2);
}
#[test]
fn retained_controller_continues_pending_work_and_cold_discards_it() {
    for retain in [false, true] {
        let mut ctrl = fixture();
        prepare(&mut ctrl, 192, 123);
        issue(&mut ctrl, START);
        let mut next = fixture();
        next.0
            .lock()
            .unwrap()
            .restore_volatile(&ctrl.0.lock().unwrap(), retain, false);
        next.tick(512, &mut MmioCtx::default());
        let otp = next.0.lock().unwrap();
        assert_eq!(otp.rows[192], if retain { 123 } else { 0 });
        assert_eq!(otp.usr, u32::from(!retain));
    }
}
#[test]
fn nonsecure_and_data_port_writes_fail_without_side_effects() {
    let mut ctrl = fixture();
    prepare(&mut ctrl, 192, 5);
    let mut data = OtpData(ctrl.0.clone());
    let mut ns = MmioCtx::default();
    ns.nonsecure = true;
    ctrl.write(0x100, START, 4, 0, &mut ns);
    assert!(ns.faulted());
    ctrl.tick(1024, &mut MmioCtx::default());
    for mode in [0, 0x11] {
        ctrl.write(0x128, mode, 4, 0, &mut MmioCtx::default());
        for base in [0, 0x4000, 0x8000, 0xc000] {
            let c = &mut MmioCtx::default();
            data.read(base, 4, c);
            assert!(c.faulted());
        }
    }
    ctrl.write(0x128, 1, 4, 0, &mut MmioCtx::default());
    let c = &mut MmioCtx::default();
    data.write(0xc300, 1, 4, 0, c);
    assert!(c.faulted());
    assert_eq!(ctrl.read(0x164, 4, c), 4);
    assert!(ctrl.0.lock().unwrap().burns.is_empty());
}

#[path = "otp_dma_tests.rs"]
mod dma_tests;

#[test]
fn every_byte_subset_preserves_prior_bits_and_cannot_touch_neighbors() {
    let mut ctrl = fixture();
    for mask in 0..=255 {
        let row = 256 + mask;
        ctrl.0
            .lock()
            .unwrap()
            .arm_fault(row, Fault::Partial(mask as u32))
            .unwrap();
        prepare(&mut ctrl, row as u32, 0xff);
        issue(&mut ctrl, START);
        ctrl.tick(512, &mut MmioCtx::default());
        issue(&mut ctrl, STOP);
    }
    let mut expected = factory_rows(*b"sim-only");
    for i in 0..256 {
        expected[i + 256] = i as u32;
    }
    let mut otp = ctrl.0.lock().unwrap();
    assert_eq!(otp.rows, expected);
    assert_eq!(otp.burns.len(), 255);
    let (events, lost) = otp.drain_events();
    assert_eq!((events.len(), lost), (3 * 256, 0));
}
#[test]
fn reset_clears_key_presentation_and_preserves_a_locked_key() {
    let mut ctrl = fixture();
    {
        let mut o = ctrl.0.lock().unwrap();
        o.rows[0xf48..0xf50].fill(ecc_encode(1));
        o.rows[KEY1_VALID_ROW] = 0x010101;
        o.rows[PAGE0_LOCK0_ROW + 6] = 0x414141;
        o.power_up();
    }
    let c = &mut MmioCtx::default();
    for word in 0..4 {
        ctrl.write(0x138 + 4 * word, 0x10001, 4, 0, c);
    }
    prepare(&mut ctrl, 192, 42);
    issue(&mut ctrl, START);
    ctrl.write(0x138, 0, 4, 0, c);
    ctrl.tick(512, c);
    let mut o = ctrl.0.lock().unwrap();
    assert_eq!(o.rows[192], 0);
    assert!(o.events.iter().any(|e| e.phase == Phase::Start));
    assert!(o.events.iter().any(|e| e.phase == Phase::Denied));
    o.keys.enter(0, 0x10001);
    assert!(o.writable(192));
    o.power_up();
    assert!(!o.writable(192));
    assert!(!o.writable(0xf48));
}
