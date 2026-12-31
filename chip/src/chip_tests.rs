// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use crate::elf::Symbol;

const PANIC_START: u32 = 0x1000_0100;
const CALLER_START: u32 = 0x1000_0400;

fn chip(size: u32) -> Chip {
    let elf = Arc::new(Elf {
        segments: Vec::new(),
        symbols: vec![
            Symbol {
                name: "rust_begin_unwind".into(),
                value: PANIC_START | 1,
                size,
            },
            Symbol {
                name: "panic_caller".into(),
                value: CALLER_START | 1,
                size: 8,
            },
            Symbol {
                name: "next_function".into(),
                value: (CALLER_START + 8) | 1,
                size: 8,
            },
        ],
    });
    let (flash, _) = Flash::open(None, &elf).unwrap();
    let mut rom = vec![0; 256];
    rom[..4].copy_from_slice(&0x2008_0000u32.to_le_bytes());
    rom[4..8].copy_from_slice(&0x101u32.to_le_bytes());
    Chip::power_up(
        &rom,
        elf,
        &[0x55; 32],
        &flash,
        otp::factory_rows([1; 8]),
        None,
    )
    .unwrap()
}

#[test]
fn otp_bootdis_next_survives_software_writes() {
    // RP2350 OTP_BOOTDIS. NEXT is sticky until a core power transition.
    let mut chip = chip(8);
    let reg = otp::OTP_BASE + 0x160;
    let bus = &mut chip.emu.bus;
    assert_eq!(bus.read32(reg, 0), 0);
    bus.write32(reg, 2, 0);
    assert_eq!(bus.read32(reg, 0), 2);
    for value in [0, 1, u32::MAX] {
        bus.write32(reg, value, 0);
        assert_eq!(bus.read32(reg, 0), 2, "NEXT lost after {value:#x}");
    }
}

#[test]
fn otp_bootdis_latches_on_core_power_down_without_changing_rows() {
    let mut device = chip(8);
    let rows = device.otp_rows();
    let reg = otp::OTP_BASE + 0x160;
    for (before, after) in [(0, 0), (2, 1), (1, 1), (3, 1)] {
        device.emu.bus.write32(reg, before & 2, 0);
        assert_eq!(device.emu.bus.read32(reg, 0), before);
        device
            .otp
            .lock()
            .unwrap()
            .latch_bootdis_on_core_power_down();
        assert_eq!(device.emu.bus.read32(reg, 0), after);
    }
    device.emu.bus.write32(reg, 1, 0);
    assert_eq!(device.emu.bus.read32(reg, 0), 0);
    assert_eq!(device.otp_rows(), rows);
    assert!(device.otp_burned().is_none());
}

#[test]
fn bundled_boards_resume_at_the_polling_instruction_after_a_wait() {
    polling_wait(false);
    polling_wait(true);
}

fn polling_wait(display: bool) {
    use rp2350_emu::peripherals::timer::{TIMER0_BASE, TIMERAWH_OFFSET};
    const RESETS_CLR: u32 = 0x4002_3000;
    const TICKS_TIMER0: u32 = 0x4010_8018;
    const REF_MHZ: u32 = 12;
    // `embassy_time::block_for`'s loop: r0 is the timer, r4:ip the deadline.
    const LOOP: [u16; 11] = [
        0x6801, 0x6843, 0x6802, 0x4291, 0xd1fa, 0xebb3, 0x020c, 0x41a1, 0xbf28, 0xbdd0, 0xe7f4,
    ];
    let mut chip = chip(12);
    if display {
        chip.enable_panel(super::super::touch::SharedTouch::default())
            .unwrap();
    }
    chip.emu.bus.atomics.set_halted(1);
    let start = super::super::stacks::SRAM_BASE;
    chip.plant_sram(start, &LOOP.map(u16::to_le_bytes).concat());
    chip.emu.bus.write32(RESETS_CLR, u32::MAX, 0);
    chip.emu.bus.write32(TICKS_TIMER0 + 4, REF_MHZ, 0);
    chip.emu.bus.write32(TICKS_TIMER0, 1, 0);
    let regs = &mut chip.emu.core_mut(0).regs;
    regs.set_pc(start);
    regs.r[0] = TIMER0_BASE + TIMERAWH_OFFSET;
    regs.r[4] = 1;
    // Past the first clock tick, every register the loop keeps is in place.
    for _ in 0..32 {
        chip.step(RUN_QUANTUM).unwrap();
    }
    for step in 0..4 * display_wait::SAMPLE_EVERY {
        chip.step_bundled(step, false).unwrap();
    }
    let pc = chip.emu.core(0).regs.pc();
    let before = chip.cycles();
    chip.step_bundled(display_wait::SAMPLE_EVERY, false)
        .unwrap();
    assert!(chip.cycles() - before > u64::from(RUN_QUANTUM));
    assert_eq!(chip.emu.core(0).regs.pc(), pc);
    assert!(!chip.emu.core(0).is_halted());
    chip.step_bundled(display_wait::SAMPLE_EVERY + 1, false)
        .unwrap();
    assert_ne!(chip.emu.core(0).regs.pc(), pc);
    chip.emu.core_mut(1).regs.set_pc(start);
    chip.emu.bus.atomics.clear_halted(1);
    let before = chip.cycles();
    chip.step_bundled(2 * display_wait::SAMPLE_EVERY, false)
        .unwrap();
    assert_eq!(chip.cycles() - before, u64::from(RUN_QUANTUM));
    assert_ne!(chip.emu.core(1).regs.pc(), start);
}

#[test]
fn live_panel_only_advances_the_nonsecure_usb_timer() {
    use rp2350_emu::peripherals::timer::{PAUSE_OFFSET, TIMER0_BASE, TIMER1_BASE, TIMERAWL_OFFSET};
    const RESETS_CLR: u32 = 0x4002_3000;
    let mut chip = chip(12);
    chip.enable_panel(super::super::touch::SharedTouch::default())
        .unwrap();
    chip.emu.bus.write32(RESETS_CLR, u32::MAX, 0);
    for paused in [0, 1] {
        chip.emu.bus.write32(TIMER0_BASE + PAUSE_OFFSET, paused, 0);
        let us = (1 + paused) * 250_000;
        chip.sync_usb_clock(u64::from(us) * 1000);
        chip.sync_usb_clock(u64::from(us) * 1000);
        assert_eq!(chip.emu.bus.read32(TIMER1_BASE + TIMERAWL_OFFSET, 0), us);
        assert_eq!(chip.emu.bus.read32(TIMER0_BASE + TIMERAWL_OFFSET, 0), 0);
        assert_eq!(chip.emu.bus.read32(TIMER0_BASE + PAUSE_OFFSET, 0), paused);
        assert_eq!(chip.now_ns(), 0);
    }
}

#[test]
fn display_board_releases_wake_and_observes_pwm_instead_of_an_invented_brightness() {
    let mut chip = chip(12);
    chip.enable_panel(super::super::touch::SharedTouch::default())
        .unwrap();
    chip.step(1).unwrap();
    assert_ne!(chip.emu.gpio_read_all() & u64::from(WAKE_BUTTON), 0);
    chip.press_wake(true);
    chip.step(1).unwrap();
    assert_eq!(chip.emu.gpio_read_all() & u64::from(WAKE_BUTTON), 0);
    chip.press_wake(false);
    chip.step(1).unwrap();
    assert_ne!(chip.emu.gpio_read_all() & u64::from(WAKE_BUTTON), 0);
    chip.emu.bus.write32(BACKLIGHT_TOP, 255, 0);
    chip.emu.bus.write32(BACKLIGHT_CC, 128, 0);
    chip.emu.bus.write32(BACKLIGHT_CSR, 1, 0);
    assert_eq!(chip.backlight(), (128, 255));
    chip.emu.bus.write32(BACKLIGHT_CSR, 0, 0);
    assert_eq!(chip.backlight(), (0, 255));
}

fn stack_chip(nonsecure: bool) -> Chip {
    const NS_VECTOR: u32 = 0x1000_1000;
    let mut chip = chip(12);
    let elf = Arc::get_mut(&mut chip.elf).unwrap();
    for (name, value, size) in [
        ("_stack_end", 0x2000_0000, 0),
        ("_stack_start", 0x2000_1000, 0),
        ("core1::CORE1_STACK", 0x2000_2000, 4096),
    ] {
        elf.symbols.push(Symbol {
            name: name.into(),
            value,
            size,
        });
    }
    let mut vectors = 0x2007_8000u32.to_le_bytes().to_vec();
    vectors.extend_from_slice(&(NS_VECTOR + 9).to_le_bytes());
    vectors.extend_from_slice(&[0, 0xbf, 0, 0xbf, 0, 0xbf]);
    elf.segments.push(crate::elf::Segment {
        paddr: NS_VECTOR,
        data: vectors.clone(),
    });
    chip.emu
        .bus
        .memory
        .xip_write(NS_VECTOR - 0x1000_0000, &vectors);
    for index in 0..2 {
        let core = chip.emu.core_mut(index);
        core.regs.msplim = 0x2000_0000 + index as u32 * 0x2000;
        core.regs.msp = core.regs.msplim + 0xf00;
        core.regs.set_sp(core.regs.msp);
    }
    let core = chip.emu.core_mut(0);
    core.ppb.ns.vtor = NS_VECTOR;
    core.ppb.sau_ctrl = 1;
    core.ppb.sau_regions[0] = (NS_VECTOR, NS_VECTOR + 0xfe1);
    core.ppb.sau_regions[1] = (0x2007_0000, 0x2007_ffe1);
    core.ppb.sau_regions[2] = (0x1000_2000, 0x1000_2003);
    core.regs.msp_ns = 0x2007_7f00;
    core.regs.msplim_ns = 0x2007_0000;
    core.regs.set_pc(NS_VECTOR + 8);
    if nonsecure {
        core.regs.r[0] = NS_VECTOR + 8;
        core.regs.set_pc(0x1000_0080);
        chip.emu.bus.memory.xip_write(0x80, &[4, 0x47]);
        chip.step(1).unwrap();
    }
    chip
}

#[test]
fn measurement_can_start_while_core0_runs_nonsecure() {
    let mut chip = stack_chip(true);
    assert!(
        chip.begin_measurement().is_ok(),
        "a valid NS stack must not be compared to S bounds"
    );
}

fn measurement_value(report: &str, name: &str) -> u32 {
    report
        .split_whitespace()
        .find_map(|word| word.strip_prefix(&format!("{name}=")))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn painting_keeps_the_live_frames_of_both_security_banks() {
    for nonsecure in [false, true] {
        let mut chip = stack_chip(nonsecure);
        for address in [0x2000_0f00, 0x2007_7f00] {
            chip.plant_sram(address, &[0x5a; 32]);
        }
        chip.begin_measurement().unwrap();
        for address in [0x2000_0f00, 0x2007_7f00] {
            assert_eq!(chip.read_sram(address, 32), "5a".repeat(32));
        }
        let report = chip.end_measurement().unwrap();
        assert_eq!(measurement_value(&report, "core0_min"), 0x2000_0f00);
        assert_eq!(measurement_value(&report, "ns0_min"), 0x2007_7f00);
        assert_eq!(measurement_value(&report, "core1_min"), 0x2000_2f00);
    }
}

#[test]
fn instruction_sampling_keeps_secure_and_nonsecure_peaks_separate() {
    let mut chip = stack_chip(true);
    assert!(!chip.emu.core(0).is_secure());
    chip.begin_measurement().unwrap();
    chip.emu.core_mut(0).regs.set_sp(0x2007_0100);
    chip.step(1).unwrap();
    chip.emu
        .bus
        .memory
        .xip_write(0x2000, &[0x7f, 0xe9, 0x7f, 0xe9, 0, 0xbf]);
    chip.emu.core_mut(0).regs.set_pc(0x1000_2000);
    for _ in 0..16 {
        chip.step(1).unwrap();
        if chip.emu.core(0).is_secure() {
            break;
        }
    }
    assert!(chip.emu.core(0).is_secure());
    chip.emu.core_mut(0).regs.set_sp(0x2000_0080);
    chip.step(1).unwrap();
    chip.emu.core_mut(0).regs.r[0] = 0x1000_1008;
    chip.emu.core_mut(0).regs.set_pc(0x1000_0080);
    for _ in 0..16 {
        chip.step(1).unwrap();
        if !chip.emu.core(0).is_secure() {
            break;
        }
    }
    assert!(!chip.emu.core(0).is_secure());
    chip.emu.core_mut(0).regs.set_sp(0x2007_7f00);
    chip.step(1).unwrap();
    let report = chip.end_measurement().unwrap();
    assert_eq!(measurement_value(&report, "core0_min"), 0x2000_0080);
    assert_eq!(measurement_value(&report, "ns0_min"), 0x2007_0100);
}

#[test]
fn an_ns_underflow_cannot_hide_behind_a_healthy_secure_stack() {
    let mut chip = stack_chip(true);
    chip.begin_measurement().unwrap();
    chip.emu.core_mut(0).regs.set_sp(0x2006_fffc);
    chip.step(1).unwrap();
    let report = chip.end_measurement().unwrap();
    assert!(measurement_value(&report, "ns0_min") < measurement_value(&report, "ns0_low"));
    assert!(measurement_value(&report, "core0_min") >= measurement_value(&report, "core0_low"));
}

#[test]
fn invalid_ns_limits_and_process_stacks_are_refused_before_painting() {
    for nonsecure in [false, true] {
        for process_stack in [false, true] {
            let mut chip = stack_chip(nonsecure);
            chip.plant_sram(0x2000_0000, &[0x5a; 32]);
            let core = chip.emu.core_mut(0);
            if nonsecure {
                if process_stack {
                    core.regs.control = 2;
                } else {
                    core.regs.msplim = 0x2006_ffe0;
                }
            } else if process_stack {
                core.regs.control_ns = 2;
            } else {
                core.regs.msplim_ns = 0x2006_ffe0;
            }
            let error = chip.begin_measurement().unwrap_err();
            assert!(
                error.contains(if process_stack {
                    "process-stack"
                } else {
                    "ns0 is outside"
                }),
                "{error}"
            );
            assert_eq!(chip.read_sram(0x2000_0000, 32), "5a".repeat(32));
        }
    }
}

#[test]
fn ns_stack_budget_uses_the_elf_vector_instead_of_live_flash() {
    let mut chip = stack_chip(true);
    chip.emu
        .bus
        .memory
        .xip_write(0x1000, &0x2007_fff8u32.to_le_bytes());
    chip.begin_measurement().unwrap();
    let report = chip.end_measurement().unwrap();
    assert_eq!(measurement_value(&report, "ns0_top"), 0x2007_8000);
}

#[test]
fn overlapping_stack_ranges_are_refused_before_painting() {
    let mut chip = stack_chip(true);
    chip.plant_sram(0x2000_0f00, &[0x5a; 32]);
    let core = chip.emu.core_mut(0);
    core.ppb.sau_regions[1] = (0x2000_0000, 0x2007_ffe1);
    core.regs.msplim = 0x2000_0000;
    assert!(chip.begin_measurement().unwrap_err().contains("overlap"));
    assert_eq!(chip.read_sram(0x2000_0f00, 32), "5a".repeat(32));
}

#[test]
fn ambiguous_ns_attribution_is_refused_before_painting() {
    for region in [
        (0x1000_1000, 0x1000_1fe1),
        (0x2007_0000, 0x2007_0023),
        (0x2007_0000, 0x2007_0021),
    ] {
        let mut chip = stack_chip(true);
        chip.plant_sram(0x2000_0000, &[0x5a; 32]);
        chip.emu.core_mut(0).ppb.sau_regions[3] = region;
        assert!(chip.begin_measurement().unwrap_err().contains("SAU"));
        assert_eq!(chip.read_sram(0x2000_0000, 32), "5a".repeat(32));
    }
}

#[test]
fn an_ordinary_image_keeps_its_two_stack_report() {
    let mut chip = stack_chip(false);
    chip.emu.core_mut(0).ppb.ns.vtor = 0;
    chip.begin_measurement().unwrap();
    assert!(!chip.end_measurement().unwrap().contains("ns0_"));
}

#[test]
fn a_quantum_inside_either_cores_panic_handler_is_dead() {
    for core in 0..2 {
        for (size, pc, dead) in [
            (12, PANIC_START - 2, false),
            (12, PANIC_START, true),
            (12, PANIC_START + 2, true),
            (12, PANIC_START + 10, true),
            (12, PANIC_START + 12, false),
            (0, PANIC_START, true),
            (0, PANIC_START + 2, false),
        ] {
            let mut chip = chip(size);
            chip.emu.core_mut(core).regs.set_pc(pc);
            let stopped = chip.check();
            if dead {
                assert!(
                    matches!(stopped, Some(Stop::Dead(ref why))
                        if why.starts_with(&format!("core {core} panicked"))),
                    "core {core}, size {size}, pc {pc:#x}: {stopped:?}"
                );
            } else {
                assert_eq!(stopped, None, "core {core}, size {size}, pc {pc:#x}");
            }
        }
    }
}

#[test]
fn panic_caller_uses_the_instruction_before_the_return_address() {
    let mut chip = chip(12);
    chip.emu.core_mut(0).regs.set_pc(PANIC_START + 2);
    chip.emu.core_mut(0).regs.r[14] = (CALLER_START + 8) | 1;
    let stopped = chip.check();
    assert!(
        matches!(stopped, Some(Stop::Dead(ref why))
            if why.ends_with(" panic_caller")),
        "{stopped:?}"
    );
}

#[test]
fn a_secure_fault_policy_runs_cleanup_before_the_terminal_range() {
    const TERMINAL: u32 = 0x1000_0800;
    for core in 0..2 {
        let mut chip = chip(12);
        chip.fault_stop = Some((TERMINAL, 8));
        chip.hardfault = Some(CALLER_START);
        chip.fault_wait = Some((0x1000_0900, 4));
        chip.emu.core_mut(core).ppb.sfsr = 0x48;
        chip.emu.core_mut(core).ppb.sfar = 0x2008_0100;
        chip.emu.core_mut(core).regs.set_pc(CALLER_START);
        assert_eq!(chip.check(), None, "HardFault entry must run its cleanup");
        chip.emu.core_mut(core).regs.set_pc(PANIC_START + 2);
        assert_eq!(chip.check(), None, "panic entry must run its cleanup");
        for pc in [TERMINAL, TERMINAL + 2, TERMINAL + 6] {
            chip.emu.core_mut(core).regs.set_pc(pc);
            let Some(Stop::Dead(cause)) = chip.check() else {
                panic!("terminal PC {pc:#x}");
            };
            assert!(cause.contains("SFSR 0x00000048, SFAR 0x20080100"));
        }
        chip.emu.core_mut(core).regs.set_pc(0x1000_0902);
        chip.emu.core_mut(core).regs.r[14] = (TERMINAL + 6) | 1;
        assert!(
            matches!(chip.check(), Some(Stop::Dead(_))),
            "terminal WFI helper is fenced"
        );
        chip.emu.core_mut(core).regs.r[14] = (CALLER_START + 2) | 1;
        assert_eq!(chip.check(), None, "an unrelated WFI is still live");
        chip.emu.core_mut(core).regs.set_pc(TERMINAL + 8);
        assert_eq!(
            chip.check(),
            None,
            "next symbol is outside the terminal range"
        );
    }
}

#[test]
fn mounted_sha_observes_assertion_and_release() {
    let mut device = chip(8);
    let bus = &mut device.emu.bus;
    let bit = 1 << 17;
    bus.write32(0x4002_3000, bit, 0);
    let initial = bus.read32(SHA256_BASE, 0);
    assert_ne!(initial, 0);
    bus.write32(SHA256_BASE, 1, 0);
    for _ in 0..16 {
        bus.write32(SHA256_BASE + 4, 42, 0);
    }
    let sum = bus.read32(SHA256_BASE + 8, 0);
    bus.write32(0x4002_2000, bit, 0);
    assert_eq!(bus.read32(SHA256_BASE, 0), 0);
    bus.write32(0x4002_3000, bit, 0);
    assert_eq!(bus.read32(SHA256_BASE, 0), initial);
    assert_ne!(bus.read32(SHA256_BASE + 8, 0), sum);
}

#[test]
fn reset_contract_is_visible_before_the_first_instruction() {
    use super::restart::{Cause, Retention};
    const P: u32 = 0x4010_0000;
    const B: u32 = bootram::BOOTRAM_BASE;
    const W: u32 = super::super::watchdog::WATCHDOG_BASE;
    const O: u32 = otp::OTP_BASE;
    let mut device = chip(8);
    let rows = device.otp_rows();
    let bus = &mut device.emu.bus;
    for (a, v) in [
        (B, 5),
        (B + 0x800, 6),
        (O + 12, 3),
        (W + 12, 9),
        (P + 0xd0, 7),
        (O + 0x160, 2),
        (P + 0xa8, 0x5afe_0002),
        (0x2000_0000, 25),
        (0x2000_0004, 26),
        (0x2008_1000, 27),
    ] {
        bus.write32(a, v, 0);
    }
    bus.write32(W, 1 << 31, 0);
    assert_eq!(device.watchdog_cause(), Some(Cause::WatchdogForce));
    let mut keep = Retention::ALL;
    keep.sram[1] = false;
    for (cause, reason, scratch, ot, pt, lock) in [
        (Cause::WatchdogForce, 2, 9, 2, 2, 6),
        (Cause::Core1, 2, 9, 2, 2, 6),
        (Cause::SysResetReq, 0, 9, 2, 2, 6),
        (Cause::WatchdogTimer, 1, 9, 2, 2, 6),
        (Cause::CorePowerDown, 0, 0, 1, 2, 0),
        (Cause::PowmanPsm, 0, 0, 1, 1, 0),
        (Cause::PowerOn, 0, 0, 0, 0, 0),
    ] {
        device = device.restart(cause, keep, &[55; 32]).unwrap();
        assert_eq!(device.otp_rows(), rows);
        assert!(device.otp_burned().is_none());
        let bus = &mut device.emu.bus;
        let warm = cause != Cause::PowerOn;
        for (addr, expected) in [
            (W + 8, reason),
            (W + 12, scratch),
            (O + 0x160, ot),
            (P + 0xa8, pt),
            (B + 0x800, lock),
            (O + 12, if lock == 6 { 3 } else { 0 }),
            (B, 5 * u32::from(warm)),
            (P + 0xd0, 7 * u32::from(warm)),
            (0x2000_0000, 25 * u32::from(warm)),
            (0x2000_0004, 0),
            (0x2008_1000, 27 * u32::from(warm)),
        ] {
            assert_eq!(bus.read32(addr, 0), expected, "{cause:?} {addr:#x}");
        }
    }
}

#[test]
fn scheduled_usb_observes_cold_boot_before_resuming() {
    use experiment::Action::*;
    let mut device = chip(8);
    device.plant_sram(0x2000_0000, &[0x33; 4]);
    let data = [0x71; 1024];
    let mut transfers = 0;
    let device = device
        .replay(
            b"schedule",
            &data,
            &[
                Connect,
                Disconnect,
                Connect,
                Blocks { first: 1, count: 1 },
                PowerOn { button: true },
                Connect,
                Observe,
                Blocks { first: 0, count: 1 },
                Disconnect,
            ],
            |chip, sector| {
                assert_eq!(sector, &[0x71; 512]);
                assert_eq!(
                    chip.emu.bus.memory.sram_read32(0),
                    if transfers == 0 { 0x33333333 } else { 0 }
                );
                transfers += 1;
                Ok(())
            },
            |chip| {
                assert!(chip.bootsel.load(Ordering::Relaxed));
                assert_eq!(chip.cycles(), 0);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(transfers, 2);
    assert!(
        device
            .replay(
                b"schedule",
                &data,
                &[
                    PowerOn { button: false },
                    Connect,
                    Blocks { first: 0, count: 1 }
                ],
                |_, _| panic!("missing observation"),
                |_| Ok(())
            )
            .is_err()
    );
}

#[test]
fn rejected_schedules_do_not_send_or_hide_missing_cuts() {
    use experiment::{Action::*, Cut};
    for actions in [
        vec![
            Connect,
            Blocks {
                first: usize::MAX,
                count: 2,
            },
        ],
        vec![Connect, Blocks { first: 0, count: 1 }],
        vec![Arm(Cut::Erase(0)), PowerOn { button: false }],
        vec![Arm(Cut::Program(1)), Arm(Cut::Erase(1))],
        vec![PowerOn { button: false }],
    ] {
        assert!(
            chip(8)
                .replay(
                    b"schedule",
                    &[0; 511],
                    &actions,
                    |_, _| panic!(),
                    |_| Ok(())
                )
                .is_err()
        );
    }
}

#[test]
fn rom_watchdog_requires_the_selected_domains_and_a_real_request() {
    let mut device = chip(8);
    device.emu.bus.write32(PSM_BASE + 8, !1, 0);
    assert!(
        device
            .restart_rom_watchdog(b"reset", [true; 10], true)
            .is_err()
    );
    let mut device = chip(8);
    device.emu.bus.write32(WATCHDOG_BASE, 1 << 31, 0);
    assert!(
        device
            .restart_rom_watchdog(b"reset", [true; 10], true)
            .is_err()
    );
    let mut device = chip(8);
    let b = &mut device.emu.bus;
    b.write32(otp::OTP_BASE + 12, 3, 0);
    b.write32(bootram::BOOTRAM_BASE + 0x800, 7, 0);
    b.write32(bootram::BOOTRAM_BASE, 9, 0);
    b.write32(PSM_BASE + 8, !1, 0);
    b.write32(WATCHDOG_BASE, 1 << 31, 0);
    let mut next = device
        .restart_rom_watchdog(b"reset", [true; 10], true)
        .unwrap();
    let b = &mut next.emu.bus;
    assert_eq!(b.read32(WATCHDOG_BASE + 8, 0), 2);
    assert_eq!(b.read32(otp::OTP_BASE + 12, 0), 0);
    assert_eq!(b.read32(bootram::BOOTRAM_BASE + 0x800, 0), 0);
    assert_eq!(b.read32(bootram::BOOTRAM_BASE, 0), 9);
}

#[test]
fn otp_votes_ecc_and_locks_share_the_mounted_apertures() {
    let mut device = chip(8);
    let mut rows = device.otp_rows();
    rows[otp::CRIT1_ROW..otp::CRIT1_ROW + 3].fill(1);
    rows[otp::KEY1_VALID_ROW] = 0x010001;
    rows[otp::KEY1_VALID_ROW + 1] = 0x010000;
    rows[192] = otp::ecc_encode(0x3311) ^ 1;
    rows[193] = otp::ecc_encode(0x1234) ^ 3;
    {
        let mut otp = device.otp.lock().unwrap();
        otp.rows.clone_from(&rows);
        otp.power_up();
    }
    let bus = &mut device.emu.bus;
    let o = otp::OTP_BASE;
    assert_eq!(bus.read32(o + 0x148, 0) & 1, 1);
    assert_eq!(bus.read32(o + 0x14c, 0), 2);
    assert_eq!(bus.read16(otp::OTP_DATA_BASE + 384, 0), 0x3311);
    assert_eq!(bus.read32(otp::OTP_DATA_BASE + 0x4000 + 768, 0), rows[192]);
    assert!(!bus.bus_fault(0));
    assert_eq!(bus.read16(otp::OTP_DATA_BASE + 0x8000 + 386, 0), 0);
    assert!(bus.bus_fault(0));
    bus.clear_bus_fault(0);
    bus.write32(o + 12, 0xffff_fff3, 0);
    bus.write32(o + 0x3000 + 12, 3, 0);
    assert_eq!(bus.read32(o + 12, 0), 3);
    assert_eq!(bus.read16(otp::OTP_DATA_BASE + 384, 0), 0xffff);
    assert_eq!(device.otp_rows(), rows);
    assert!(device.otp_burned().is_none());
}

#[test]
fn watchdog_selection_controls_otp_as_a_unit() {
    use super::restart::Retention;
    for selected in [true, false] {
        let mut d = chip(8);
        let b = &mut d.emu.bus;
        b.write32(otp::OTP_BASE + 12, 1, 0);
        b.write32(otp::OTP_BASE + 0x128, 0, 0);
        b.write32(otp::OTP_BASE + 0x168, 4, 0);
        b.write32(
            PSM_BASE + 8,
            if selected { 0x01ff_fffe } else { 0x01ff_fffc },
            0,
        );
        b.write32(WATCHDOG_BASE, 1 << 31, 0);
        let mut n = d
            .restart_selected_watchdog(
                if selected {
                    Retention::ALL
                } else {
                    Retention::NONE
                },
                b"reset",
            )
            .unwrap();
        let b = &mut n.emu.bus;
        assert_eq!(b.read32(otp::OTP_BASE + 12, 0), u32::from(!selected));
        assert_eq!(b.read32(otp::OTP_BASE + 0x128, 0), u32::from(selected));
        assert_eq!(b.read32(otp::OTP_BASE + 0x168, 0), 4 * u32::from(!selected));
    }
}
