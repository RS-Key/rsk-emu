// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
fn keyed(selector: u32) -> OtpCtrl {
    let mut rows = factory_rows(*b"sim-only");
    for key in 0..6 {
        rows[KEY1_VALID_ROW + key] = 0x010100;
        rows[0xf48 + key * 8..0xf50 + key * 8].fill(ecc_encode((key + 1) as u16));
    }
    rows[PAGE0_LOCK0_ROW + 6] = selector * 0x010101;
    rows[192] = ecc_encode(17);
    OtpCtrl(Arc::new(Mutex::new(OtpCore::new(
        rows,
        Arc::new(Mutex::new(Vec::new())),
    ))))
}
fn enter(ctrl: &mut OtpCtrl, key: u32) {
    let c = &mut MmioCtx::default();
    for word in 0..4 {
        let address = 0x138 + 4 * word;
        ctrl.write(address, key * 0x10001, 4, 0, c);
        assert_eq!(ctrl.read(address, 4, c), 0);
    }
}
#[test]
fn six_keys_read_write_no_key_and_thermometer_cross_product() {
    let mut ctrl = keyed(0);
    for read in 0..=7 {
        for write in 0..=7 {
            for no_key in [0, 64] {
                {
                    let mut o = ctrl.0.lock().unwrap();
                    o.rows[PAGE0_LOCK0_ROW + 6] = (read * 8 + write + no_key) * 0x010101;
                    o.power_up();
                }
                for entered in 0..=7 {
                    enter(&mut ctrl, entered);
                    let mut o = ctrl.0.lock().unwrap();
                    let valid = (1..=6).contains(&entered);
                    let rw = (read == 0 && write == 0) || (valid && write == entered);
                    let ro = rw || (valid && read == entered) || no_key == 0;
                    for lock in 0..16 {
                        o.sw_lock[3] = lock;
                        assert_eq!(o.writable(192), rw && lock & 3 == 0);
                        assert_eq!(o.readable(192, false), ro && lock & 2 == 0);
                        assert_eq!(o.readable(192, true), ro && lock & 8 == 0);
                    }
                }
            }
        }
    }
}
#[test]
fn valid_key_rows_hidden_bad_ecc_denies_and_clear_relocks() {
    let mut ctrl = keyed(65);
    let mut data = OtpData(ctrl.0.clone());
    for row in 0xf48..0xf78 {
        for (alias, stride) in [(0, 2), (0x4000, 4), (0x8000, 2), (0xc000, 4)] {
            let c = &mut MmioCtx::default();
            assert_eq!(
                data.read(alias + row * stride, 4, c),
                if alias >= 0x8000 { 0 } else { u32::MAX }
            );
            assert_eq!(c.faulted(), alias >= 0x8000);
        }
        assert!(!ctrl.0.lock().unwrap().writable(row as usize));
    }
    enter(&mut ctrl, 1);
    assert!(ctrl.0.lock().unwrap().writable(192));
    enter(&mut ctrl, 0);
    assert!(!ctrl.0.lock().unwrap().readable(192, false));
    for mask in [1, 3] {
        {
            let mut o = ctrl.0.lock().unwrap();
            o.rows[0xf48] = ecc_encode(1) ^ mask;
            o.power_up();
        }
        enter(&mut ctrl, 1);
        assert_eq!(ctrl.0.lock().unwrap().writable(192), mask == 1);
    }
}
#[test]
fn factory_defaults_and_e28_separate_lock_owner_from_key_selector() {
    let mut ctrl = keyed(65);
    {
        let mut o = ctrl.0.lock().unwrap();
        for (page, lock) in [(0, 5), (1, 4), (2, 4), (62, 4), (63, 4)] {
            assert_eq!(o.sw_lock[page], lock);
        }
        assert!(!o.writable(0) && !o.writable(PAGE0_LOCK0_ROW));
        assert!(o.writable(PAGE0_LOCK0_ROW + 6));
        o.rows[PAGE0_LOCK0_ROW + 124] = 0x414141;
        o.rows[PAGE0_LOCK0_ROW + 126] = 0x424242;
        o.power_up();
    }
    for key in 0..=2 {
        enter(&mut ctrl, key);
        let o = ctrl.0.lock().unwrap();
        for page in [3, 31, 32, 55] {
            let row = PAGE0_LOCK0_ROW + 2 * page;
            let allowed = if page < 32 { key == 1 } else { key == 2 };
            assert_eq!(o.writable(row), allowed);
            assert_eq!(o.readable(row, false), allowed);
        }
    }
    enter(&mut ctrl, 1);
    ctrl.write(12, 1, 4, 0, &mut MmioCtx::default());
    assert!(!ctrl.0.lock().unwrap().writable(PAGE0_LOCK0_ROW + 6));
}
