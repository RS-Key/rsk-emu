// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Serial DMA interleavings against synthetic, in-memory mounts.
use crate::otp::{OTP_BASE, OtpCtrl, Phase};
use crate::qspi::{QMI_BASE, Qmi};
use rp2350_emu::{
    Config, Emulator, MmioAliasing,
    observe::{Kind, Master},
};
use std::sync::{Arc, Mutex};

const SOURCE: u32 = 0x2000_0100;
const DMA: u32 = 0x5000_0000;
const ISSUE: u32 = 1 | (2 << 2) | (63 << 17);
const WRITE_ERROR: u32 = 1 << 29;

fn transfer(emu: &mut Emulator, port: u32, word: u32) -> bool {
    let b = &mut emu.bus;
    b.write32(0x4002_3000, 1 << 2, 0);
    b.write32(SOURCE, word, 0);
    b.write32(DMA, SOURCE, 0);
    b.write32(DMA + 4, port, 0);
    b.write32(DMA + 8, 1, 0);
    b.write32(DMA + 12, ISSUE, 0);
    for _ in 0..32 {
        b.tick_dma();
        if b.read32(DMA + 12, 0) & (1 << 24) == 0 {
            break;
        }
    }
    assert_eq!(b.read32(DMA + 12, 0) & (1 << 24), 0, "unfinished DMA beat");
    assert!(!b.bus_fault(0));
    b.read32(DMA + 12, 0) & WRITE_ERROR == 0
}

#[test]
fn dma_start_respects_otp_lock_and_accessctrl() {
    use super::{START, fixture, prepare};
    for (allow, locked) in [(false, false), (true, true), (true, false)] {
        let mut emu = Emulator::new(Config::default());
        let mut ctrl = fixture();
        prepare(&mut ctrl, 192, 42);
        if locked {
            use rp2350_emu::{MmioCtx, MmioDevice};
            ctrl.write(12, 1, 4, 0, &mut MmioCtx::default());
        }
        emu.mount_mmio(
            OTP_BASE,
            4096,
            MmioAliasing::Atomic,
            OtpCtrl(ctrl.0.clone()),
        )
        .unwrap();
        if !allow {
            emu.bus.write32(0x4006_00a8, 0xacce_00bc, 0);
        }
        assert_eq!(transfer(&mut emu, OTP_BASE + 0x100, START), allow);
        let mut otp = ctrl.0.lock().unwrap();
        otp.advance(1024, 0);
        let (events, lost) = otp.drain_events();
        let events = events
            .into_iter()
            .filter(|e| e.phase != Phase::Locked)
            .collect::<Vec<_>>();
        assert_eq!(lost, 0);
        assert!(events.iter().all(|e| e.master == Some(Master::Dma(0))));
        assert_eq!(
            events.last().map(|e| e.phase),
            if !allow {
                None
            } else if locked {
                Some(Phase::Denied)
            } else {
                Some(Phase::Committed)
            }
        );
        assert_eq!(otp.rows[192], if allow && !locked { 42 } else { 0 });
    }
}

#[test]
fn dma_qmi_is_gated_before_dispatch_and_xip_observes_accepted_changes() {
    const CSR: u32 = QMI_BASE + 0x1000;
    const TX: u32 = QMI_BASE + 4;
    const CS: u32 = 1 | 4;
    const NOPUSH: u32 = 1 << 20;
    for allowed in [false, true] {
        let mut emu = Emulator::new(Config::default());
        emu.load_flash(&vec![0xff; 2 * 1024 * 1024]);
        emu.mount_mmio(
            QMI_BASE,
            4096,
            MmioAliasing::Atomic,
            Qmi::new(Arc::new(Mutex::new(Vec::new()))),
        )
        .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ledger = seen.clone();
        emu.bus
            .start_observing(move |e| {
                if matches!(e.kind, Kind::FlashChange | Kind::Mmio { .. }) {
                    ledger.lock().unwrap().push(e);
                }
                true
            })
            .unwrap();
        if allowed {
            emu.bus.write32(0x4006_00e4, 0xacce_00f8, 0);
        }
        assert_eq!(emu.bus.read32(0x1000_0100, 0), u32::MAX);
        for bytes in [&[6u8][..], &[2, 0, 1, 0, 0x55][..]] {
            assert_eq!(transfer(&mut emu, CSR, CS), allowed);
            if !allowed {
                break;
            }
            for &byte in bytes {
                assert!(transfer(&mut emu, TX, NOPUSH | u32::from(byte)));
            }
            assert!(transfer(&mut emu, CSR, CS));
        }
        let counts = emu.bus.stop_observing().unwrap();
        assert_eq!(counts.dropped, 0);
        for core in 0..=1 {
            assert_eq!(
                emu.bus.read32(0x1000_0100, core),
                if allowed { 0xffff_ff55 } else { u32::MAX }
            );
        }
        let trace = seen.lock().unwrap();
        assert_eq!(
            trace.iter().filter(|e| e.kind == Kind::FlashChange).count(),
            usize::from(allowed)
        );
        assert_eq!(
            trace.iter().filter(|e| e.master == Master::Dma(0)).count(),
            if allowed { 10 } else { 0 }
        );
    }
}
