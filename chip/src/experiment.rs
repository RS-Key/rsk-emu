// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! In-memory serial experiments. The caller supplies the actual USB transport.

use super::restart::{Cause, Retention};
use super::*;
pub use rp2350_emu::observe::{Counts, Event, Kind, Master, Region};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cut {
    Erase(u64),
    Program(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Connect,
    Disconnect,
    Arm(Cut),
    Blocks { first: usize, count: usize },
    PowerOn { button: bool },
    Observe,
}

impl Chip {
    /// One virtual fault, consumed by the next permitted START for this row.
    pub fn arm_otp_fault(
        &mut self,
        row: usize,
        fault: crate::otp::Fault,
    ) -> Result<(), &'static str> {
        self.otp.lock().unwrap().arm_fault(row, fault)
    }

    /// Events for this reset epoch and the number lost to the bounded buffer.
    pub fn drain_otp_events(&mut self) -> (Vec<crate::otp::Event>, u64) {
        self.otp.lock().unwrap().drain_events()
    }

    pub fn start_observing(
        &mut self,
        sink: impl FnMut(Event) -> bool + Send + 'static,
    ) -> Result<(), &'static str> {
        self.emu.bus.start_observing(sink)
    }

    pub fn stop_observing(&mut self) -> Option<Counts> {
        self.emu.bus.stop_observing()
    }

    /// The two ROM reboot entries intercepted on this core, if resolved.
    pub fn reboot_entries(&self, core: usize) -> Option<[Option<u32>; 2]> {
        if core > 1 {
            return None;
        }
        let c = self.emu.core(core);
        Some([c.bootrom_reboot_hook_pc_s, c.bootrom_reboot_hook_pc_ns])
    }

    /// Select instruction execution at one reboot entry before the first step.
    pub fn execute_reboot_entry(&mut self, secure: bool) -> Result<(), &'static str> {
        if self.cycles() != 0 {
            return Err("select ROM entries before stepping");
        }
        for i in 0..2 {
            let c = self.emu.core_mut(i);
            let entry = if secure {
                &mut c.bootrom_reboot_hook_pc_s
            } else {
                &mut c.bootrom_reboot_hook_pc_ns
            };
            *entry = None;
        }
        Ok(())
    }

    pub fn arm_flash_cut(&mut self, cut: Cut) -> Result<(), &'static str> {
        let q = self
            .emu
            .bus
            .mmio_device_mut::<Qmi>(self.h_qmi)
            .ok_or("missing QMI")?;
        if q.flash.cut_armed() {
            return Err("cut already armed");
        }
        match cut {
            Cut::Erase(n) => q.flash.arm_erase_cut(n),
            Cut::Program(n) => q.flash.arm_cut(n),
        }
        Ok(())
    }

    /// Replay complete 512-byte sectors. A cut must be followed by a power
    /// cycle. Observe the first decision before any new transfer.
    pub fn replay(
        mut self,
        seed: &[u8],
        image: &[u8],
        actions: &[Action],
        mut send: impl FnMut(&mut Self, &[u8]) -> Result<(), String>,
        mut observe: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<Self, String> {
        let mut connected = false;
        let mut decision = false;
        for &action in actions {
            if self.program_cut().is_some() && !matches!(action, Action::PowerOn { .. }) {
                return Err("power cycle required after cut".into());
            }
            match action {
                Action::Connect | Action::Disconnect => {
                    let next = action == Action::Connect;
                    if next == connected {
                        return Err("duplicate link transition".into());
                    }
                    connected = next;
                    self.usb
                        .lock()
                        .unwrap()
                        .host_connection(connected, self.cycles());
                }
                Action::Arm(cut) => self.arm_flash_cut(cut)?,
                Action::Blocks { first, count } => {
                    if !connected || decision || count == 0 {
                        return Err("transfer out of order".into());
                    }
                    let data = first
                        .checked_mul(512)
                        .zip(first.checked_add(count).and_then(|n| n.checked_mul(512)))
                        .and_then(|(a, b)| image.get(a..b))
                        .ok_or("incomplete sector range")?;
                    let result = send(&mut self, data);
                    if self.program_cut().is_none() {
                        result?;
                    } else if result.is_ok() {
                        return Err("transfer completed past cut".into());
                    }
                }
                Action::PowerOn { button } => {
                    if decision {
                        return Err("unobserved restart".into());
                    }
                    if self.program_cut_armed() && self.program_cut().is_none() {
                        return Err("cut was not reached".into());
                    }
                    self.cut_flash();
                    self = self.restart(Cause::PowerOn, Retention::NONE, seed)?;
                    self.press_bootsel(button);
                    connected = false;
                    decision = true;
                }
                Action::Observe => {
                    if !decision {
                        return Err("no restart to observe".into());
                    }
                    observe(&mut self)?;
                    decision = false;
                }
            }
        }
        if decision || self.program_cut_armed() {
            return Err("unfinished replay".into());
        }
        Ok(self)
    }
}
