// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Serial A4 subset of DS-3 §§13.3, 13.9 and the ROM's raw programming sequence.
use super::*;
use rp2350_emu::observe::Master;

// Synthetic clk_sys delays. The bridge and the array finish independently.
const BRIDGE: u32 = 16;
const PULSE: u32 = 512;
const DONE: u32 = 1 << 4;
const MISS: u32 = 1 << 8;
const VALID: u32 = 1;
const FLAG: u32 = 1 << 12;
const WRITE_FAIL: u32 = 2;
const DAP: u8 = 2;
const PMC: u8 = 0x3a;
const STATUS: usize = 0x3f;
const TRACE_LIMIT: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    DropWrite,
    Partial(u32),
    GuardedRead,
    StuckBusy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Start,
    Committed,
    Unchanged,
    Denied,
    Interrupted,
    ReadFault,
    Stop,
    Locked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub cycle: u64,
    pub master: Option<Master>,
    pub row: usize,
    pub phase: Phase,
}

#[derive(Clone, Copy)]
struct Instruction {
    left: u32,
    bits: u32,
    data: [u32; 4],
    master: Option<Master>,
}

#[derive(Clone, Copy)]
struct Pulse {
    left: u32,
    row: usize,
    data: u32,
    master: Option<Master>,
    fault: Option<Fault>,
}

#[derive(Clone)]
pub(super) struct Bridge {
    pub(super) status: u32,
    pub(super) wdata: [u32; 4],
    pub(super) rdata: [u32; 4],
    dap: [u8; 64],
    pmc: [u8; 64],
    instruction: Option<Instruction>,
    pulse: Option<Pulse>,
    pub(super) intr: u32,
    pub(super) inte: u32,
    pub(super) intf: u32,
}

impl Default for Bridge {
    fn default() -> Self {
        Self {
            status: FLAG,
            wdata: [0; 4],
            rdata: [0; 4],
            dap: [0; 64],
            pmc: [0; 64],
            instruction: None,
            pulse: None,
            intr: 0,
            inte: 0,
            intf: 0,
        }
    }
}

impl Bridge {
    pub(super) fn masked(&self) -> u32 {
        (self.intr & self.inte) | self.intf
    }
    pub(super) fn dispatch(&mut self, bits: u32, usr: u32, master: Option<Master>) {
        if usr != 0 || self.instruction.is_some() {
            self.status |= MISS;
            return;
        }
        self.instruction = Some(Instruction {
            left: BRIDGE,
            bits,
            data: self.wdata,
            master,
        });
    }

    pub(super) fn cancel(&mut self) -> Option<(usize, Option<Master>)> {
        if self.instruction.take().is_some() {
            self.status |= MISS;
        }
        self.pulse.take().map(|p| (p.row, p.master))
    }
    fn prepared(&self) -> bool {
        // Raw mode only. No high voltage or analogue charge pump model.
        self.dap[0x30..0x3c] == [1, 0x48, 0x29, 4, 0, 0, 31, 1, 8, 0, 1, 0]
            && self.pmc[0x30..0x3e]
                == [
                    1, 0x48, 0x13, 0xdb, 0x8f, 0x47, 0x81, 0x4b, 0x12, 0xe, 0x5d, 2, 10, 0,
                ]
            && self.pmc[STATUS] == 10
            && self.dap[0x3d] < 16
    }
    fn transfer(&mut self, inst: Instruction, target: u8, cmd: u8, write: bool) -> bool {
        let len = 1 + ((inst.bits >> 24) & 15) as usize;
        let reg = usize::from(cmd & 63);
        if reg + len > 64 || cmd >> 6 != if write { 3 } else { 2 } {
            return false;
        }
        let busy = self.pulse.is_some();
        let registers = match target {
            DAP => &mut self.dap,
            PMC => &mut self.pmc,
            _ => return false,
        };
        if write && busy {
            return false;
        }
        if !write {
            self.rdata = [0; 4];
        }
        for (i, slot) in registers[reg..reg + len].iter_mut().enumerate() {
            let shift = (i % 4) * 8;
            if write {
                *slot = if len == 1 {
                    inst.bits as u8
                } else {
                    (inst.data[i / 4] >> shift) as u8
                };
            } else {
                let b = if target == PMC && reg + i == STATUS {
                    u8::from(busy) << 7
                } else {
                    *slot
                };
                self.rdata[i / 4] |= u32::from(b) << shift;
            }
        }
        if !write {
            self.status |= VALID;
        }
        true
    }
}

impl OtpCore {
    pub(crate) fn arm_fault(&mut self, row: usize, fault: Fault) -> Result<(), &'static str> {
        if row >= ROWS
            || self.injection.is_some()
            || self.bridge.pulse.is_some()
            || self.read_fault.is_some()
        {
            return Err("invalid or busy OTP fault target");
        }
        self.injection = Some((row, fault));
        Ok(())
    }
    pub(crate) fn drain_events(&mut self) -> (Vec<Event>, u64) {
        (
            std::mem::take(&mut self.events),
            std::mem::take(&mut self.lost),
        )
    }
    pub(super) fn event(&mut self, cycle: u64, master: Option<Master>, row: usize, phase: Phase) {
        if self.events.len() < TRACE_LIMIT {
            self.events.push(Event {
                cycle,
                master,
                row,
                phase,
            });
        } else {
            self.lost = self.lost.saturating_add(1);
        }
    }
    fn start(&mut self, cycle: u64, master: Option<Master>) -> bool {
        let b = &self.bridge;
        if b.pulse.is_some() || !b.prepared() {
            return false;
        }
        let row = usize::from(b.dap[0x3c]) | (usize::from(b.dap[0x3d]) << 8);
        let data = u32::from_le_bytes([b.dap[0], b.dap[1], b.dap[0x20], 0]);
        if !self.writable(row) {
            self.event(cycle, master, row, Phase::Denied);
            self.bridge.intr |= WRITE_FAIL;
            return true;
        }
        let fault = self.injection.take_if(|(r, _)| *r == row).map(|(_, f)| f);
        self.bridge.status |= FLAG;
        self.bridge.intr &= !1;
        self.bridge.pulse = Some(Pulse {
            row,
            data,
            left: PULSE,
            master,
            fault,
        });
        self.event(cycle, master, row, Phase::Start);
        true
    }
    fn finish(&mut self, p: Pulse, cycle: u64) {
        self.bridge.status &= !FLAG;
        self.bridge.intr |= 1;
        if !self.writable(p.row) || self.usr != 0 {
            self.bridge.intr |= WRITE_FAIL;
            self.event(cycle, p.master, p.row, Phase::Denied);
            return;
        }
        let mask = match p.fault {
            Some(Fault::DropWrite) => 0,
            Some(Fault::Partial(m)) => m,
            Some(Fault::GuardedRead) => {
                self.read_fault = Some(p.row);
                u32::MAX
            }
            _ => u32::MAX,
        };
        let old = self.rows[p.row];
        self.rows[p.row] |= p.data & mask;
        let changed = old != self.rows[p.row];
        if changed {
            self.burns.push((cycle, p.row));
            self.note(cycle, format!("changed row {:#05x}", p.row));
        }
        let phase = if p.data & !mask != 0 {
            self.bridge.intr |= WRITE_FAIL;
            Phase::Interrupted
        } else if changed {
            Phase::Committed
        } else {
            Phase::Unchanged
        };
        self.event(cycle, p.master, p.row, phase);
    }
    fn execute(&mut self, inst: Instruction, cycle: u64) {
        let bits = inst.bits;
        let target = (bits >> 16) as u8;
        let cmd = (bits >> 8) as u8;
        let write = bits & (1 << 29) != 0;
        let ok = if bits & (1 << 28) != 0 {
            self.bridge.transfer(inst, target, cmd, write)
        } else if write && target == PMC && cmd == 1 {
            self.start(cycle, inst.master)
        } else if write && target == PMC && cmd == 2 {
            if let Some(p) = self.bridge.pulse.take() {
                self.event(cycle, p.master, p.row, Phase::Interrupted);
                self.bridge.intr |= WRITE_FAIL;
            }
            self.bridge.status |= FLAG;
            self.bridge.intr &= !1;
            let row =
                usize::from(self.bridge.dap[0x3c]) | (usize::from(self.bridge.dap[0x3d]) << 8);
            self.event(cycle, inst.master, row, Phase::Stop);
            true
        } else {
            false
        };
        if !ok {
            self.bridge.intr |= WRITE_FAIL;
        }
        self.bridge.status |= DONE;
    }
    pub(super) fn advance(&mut self, mut clocks: u32, mut cycle: u64) {
        while clocks != 0 {
            let b = &mut self.bridge;
            let mut delta = clocks;
            if let Some(i) = &b.instruction {
                delta = delta.min(i.left);
            }
            if let Some(p) = &b.pulse
                && p.fault != Some(Fault::StuckBusy)
            {
                delta = delta.min(p.left);
            }
            cycle = cycle.saturating_add(u64::from(delta));
            clocks -= delta;
            if let Some(p) = &mut b.pulse
                && p.fault != Some(Fault::StuckBusy)
            {
                p.left -= delta;
            }
            if let Some(i) = &mut b.instruction {
                i.left -= delta;
            }
            if let Some(p) = self.bridge.pulse.take_if(|p| p.left == 0) {
                self.finish(p, cycle);
            }
            if let Some(i) = self.bridge.instruction.take_if(|i| i.left == 0) {
                self.execute(i, cycle);
            }
        }
    }
}
