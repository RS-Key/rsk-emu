// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Explicit in-memory transitions for the serial lab. No saved profile state.

use super::*;
pub use rp2350_emu::reset::Cause;
use rp2350_emu::reset::Effect;

/// Experimental choices only for domains classified Unknown by Picoem.
#[derive(Clone, Copy, Debug)]
pub struct Retention {
    pub sram: [bool; 10],
    pub bootram: bool,
    pub boot_locks: bool,
    /// The OTP PSM stage includes the controller, entered keys and software locks.
    pub otp_locks: bool,
}

impl Retention {
    pub const NONE: Self = Self {
        sram: [false; 10],
        bootram: false,
        boot_locks: false,
        otp_locks: false,
    };
    pub const ALL: Self = Self {
        sram: [true; 10],
        bootram: true,
        boot_locks: true,
        otp_locks: true,
    };
}

fn retain(effect: Effect, choice: bool) -> bool {
    match effect {
        Effect::Retain => true,
        Effect::Unknown => choice,
        Effect::Clear | Effect::Reload | Effect::Latch => false,
    }
}

impl Chip {
    pub fn watchdog_selection(&self) -> Option<u32> {
        self.emu
            .bus
            .mmio_device::<Psm>(self.h_psm)
            .map(Psm::watchdog_selection)
    }

    /// The A4 reboot routine selects all PSM stages except PROC_COLD.
    /// DS-3 Table 564 includes OTP and BOOTRAM in that selection.
    pub fn restart_rom_watchdog(
        self,
        seed: &[u8],
        sram: [bool; 10],
        bootram: bool,
    ) -> Result<Self, String> {
        const ROM_SELECTION: u32 = 0x01ff_fffe;
        if self.watchdog_selection() != Some(ROM_SELECTION) {
            return Err("unsupported watchdog selection".into());
        }
        self.restart_selected_watchdog(
            Retention {
                sram,
                bootram,
                ..Retention::NONE
            },
            seed,
        )
    }

    pub fn watchdog_cause(&self) -> Option<Cause> {
        let w = self.emu.bus.mmio_device::<Watchdog>(self.h_watchdog)?;
        w.reset_requested.then_some(if w.forced {
            Cause::WatchdogForce
        } else {
            Cause::WatchdogTimer
        })
    }

    /// Resolve OTP reset from the mounted PSM. Other unknown domains stay explicit.
    pub fn restart_selected_watchdog(
        self,
        mut keep: Retention,
        seed: &[u8],
    ) -> Result<Self, String> {
        let cause = self.watchdog_cause().ok_or("no mounted watchdog request")?;
        let wdsel = self.watchdog_selection().ok_or("missing PSM")?;
        let domains = cause.domains_with_wdsel(wdsel);
        keep.otp_locks = retain(domains.otp_controller, keep.otp_locks);
        self.restart(cause, keep, seed)
    }

    /// Rebuild over the actual flash bytes without reapplying ELF segments.
    /// CPU-only resets preserve all other devices and the virtual clock.
    pub fn restart(mut self, cause: Cause, keep: Retention, seed: &[u8]) -> Result<Self, String> {
        let domains = cause.domains();
        if cause == Cause::Core1 {
            reset_core1(&mut self.emu);
            self.core1_hold = true;
            return Ok(self);
        }
        if cause == Cause::SysResetReq {
            let w = self
                .emu
                .bus
                .mmio_device_mut::<Watchdog>(self.h_watchdog)
                .ok_or("missing watchdog")?;
            w.regs.restart_from(&w.regs.clone(), cause);
            let bus = &self.emu.bus;
            let mut cpu = CortexM33::new(0, Arc::clone(&bus.atomics));
            cpu.regs.msp = bus.memory.rom_read32(0);
            cpu.regs.r[13] = cpu.regs.msp;
            cpu.regs.set_pc(bus.memory.rom_read32(4) & !1);
            let old = self.emu.core(0);
            cpu.bootrom_reboot_hook_pc_s = old.bootrom_reboot_hook_pc_s;
            cpu.bootrom_reboot_hook_pc_ns = old.bootrom_reboot_hook_pc_ns;
            cpu.rom_call_hooks = old.rom_call_hooks.clone();
            bus.atomics.clear_halted(0);
            bus.atomics.clear_wfe_waiting(0);
            bus.atomics.set_irq_pending(0, 0);
            bus.atomics.clear_bus_fault(0);
            bus.atomics.event_flag_consume(0);
            *self.emu.core_mut(0) = cpu;
            return Ok(self);
        }
        let old = &self.emu.bus;
        let flash = Flash::retained(old.memory.xip_bytes());
        let mut next = Self::power_up(
            old.memory.rom_bytes(),
            self.elf.clone(),
            seed,
            &flash,
            self.otp_rows(),
            None,
        )?;
        let bus = &mut next.emu.bus;
        next.flash_replaced = true;
        bus.restore_scratch(old, cause);
        let watchdog = old
            .mmio_device::<Watchdog>(self.h_watchdog)
            .ok_or("missing watchdog")?;
        bus.mmio_device_mut::<Watchdog>(next.h_watchdog)
            .ok_or("missing watchdog")?
            .regs
            .restart_from(&watchdog.regs, cause);
        let ram = old
            .mmio_device::<BootRam>(self.h_bootram)
            .ok_or("missing boot RAM")?;
        bus.mmio_device_mut::<BootRam>(next.h_bootram)
            .ok_or("missing boot RAM")?
            .restore(
                ram,
                retain(domains.bootram, keep.bootram),
                retain(domains.boot_locks, keep.boot_locks),
            );
        if domains.otp_bootdis != Effect::Clear {
            next.otp.lock().unwrap().restore_volatile(
                &self.otp.lock().unwrap(),
                retain(domains.otp_locks, keep.otp_locks),
                domains.otp_bootdis == Effect::Latch,
            );
        }
        let src = old.memory.sram_bytes();
        for (index, word) in bus
            .memory
            .sram_bytes_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let offset = index * 4;
            let bank = rp2350_emu::memory::bank_for_address(0x2000_0000 + offset as u32)
                .ok_or("unknown SRAM bank")?;
            if retain(domains.sram, keep.sram[bank as usize]) {
                word.copy_from_slice(&src[offset..offset + 4]);
            }
        }
        Ok(next)
    }
}
