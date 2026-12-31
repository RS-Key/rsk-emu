// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! OTP to the depth the bootrom and the image use it: 4096 rows of 24 bits that
//! only burn 0 -> 1, the ECC and raw apertures, page locks from PAGEn_LOCK1,
//! SBPI programming as the ROM's `otp_access` does it, CRITICAL from its copies.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rp2350_emu::peripherals::apply_alias_rmw;
use rp2350_emu::{MmioCtx, MmioDevice};

use super::Log;
#[path = "otp_locks.rs"]
mod locks;
#[path = "otp_sbpi.rs"]
mod sbpi;
pub use sbpi::{Event, Fault, Phase};

pub const OTP_BASE: u32 = 0x4012_0000;
pub const OTP_DATA_BASE: u32 = 0x4013_0000;
pub const OTP_DATA_MOUNT_SIZE: u32 = 0x1_0000;
pub const ROWS: usize = 4096;

const BOOTDIS_NOW: u32 = 1;
const BOOTDIS_NEXT: u32 = 2;

pub const CHIPID0_ROW: usize = 0x000;
pub const CRIT0_ROW: usize = 0x038;
pub const CRIT1_ROW: usize = 0x040;
pub const KEY1_VALID_ROW: usize = 0xF79;
pub const PAGE0_LOCK0_ROW: usize = 0xF80;

// ---------------------------------------------------------------------------
// ECC (varm_otp.c `otp_ecc_parity_table`, `s_otp_calculate_ecc`)
// ---------------------------------------------------------------------------

const PARITY: [u32; 6] = [
    0b0000001010110101011011,
    0b0000000011011001101101,
    0b0000001100011110001110,
    0b0000000000011111110000,
    0b0000001111100000000000,
    0b0111111111111111111111,
];

/// 16 data bits -> the 22-bit row the ROM programs for an ECC write.
pub fn ecc_encode(data: u16) -> u32 {
    let mut p = data as u32;
    for (i, m) in PARITY.iter().enumerate() {
        p |= ((p & m).count_ones() & 1) << (16 + i);
    }
    p
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ecc {
    Clean,
    Corrected,
    Uncorrectable,
}

/// Decode a raw row as the ECC aperture does.
pub fn ecc_decode(raw: u32) -> (u16, Ecc) {
    let mut v = raw & 0x3F_FFFF;
    if (raw >> 22) & 3 == 3 {
        v = !raw & 0x3F_FFFF; // bit repair by polarity
    }
    if ecc_encode(v as u16) == v {
        return (v as u16, Ecc::Clean);
    }
    for bit in 0..22 {
        let t = v ^ (1 << bit);
        if ecc_encode(t as u16) == t {
            return (t as u16, Ecc::Corrected);
        }
    }
    (v as u16, Ecc::Uncorrectable)
}

// ---------------------------------------------------------------------------
// The array and the controller state both mounts share
// ---------------------------------------------------------------------------

pub struct OtpCore {
    pub rows: Vec<u32>,
    sw_lock: [u32; 64],
    usr: u32,
    critical: u32,
    key_valid: u32,
    debugen: u32,
    debugen_lock: u32,
    archsel: u32,
    bootdis: u32,
    other: BTreeMap<u32, u32>,
    keys: locks::Keys,
    bridge: sbpi::Bridge,
    injection: Option<(usize, Fault)>,
    read_fault: Option<usize>,
    events: Vec<Event>,
    lost: u64,
    /// Changed rows only. Never copy programmed values to the trace.
    pub burns: Vec<(u64, usize)>,
    pub denied_reads: u64,
    pub faults: u64,
    first_read: std::collections::HashSet<(usize, u8)>,
    log: Log,
}

/// Bitwise 2-of-3 majority of the three bytes of a lock row.
fn vote3(row: u32) -> u32 {
    let (a, b, c) = (row & 0xFF, (row >> 8) & 0xFF, (row >> 16) & 0xFF);
    (a & b) | (a & c) | (b & c)
}

/// Bitwise "at least 3 of 8" over eight copies.
fn vote3of8(copies: &[u32]) -> u32 {
    let mut out = 0;
    for bit in 0..24 {
        let n = copies.iter().filter(|&&c| c & (1 << bit) != 0).count();
        if n >= 3 {
            out |= 1 << bit;
        }
    }
    out
}

impl OtpCore {
    pub fn new(rows: Vec<u32>, log: Log) -> Self {
        assert_eq!(rows.len(), ROWS);
        let mut c = Self {
            rows,
            sw_lock: [0; 64],
            usr: 1,
            critical: 0,
            key_valid: 0,
            debugen: 0,
            debugen_lock: 0,
            archsel: 0,
            bootdis: 0,
            other: BTreeMap::new(),
            keys: Default::default(),
            bridge: Default::default(),
            injection: None,
            read_fault: None,
            events: Vec::new(),
            lost: 0,
            burns: Vec::new(),
            denied_reads: 0,
            faults: 0,
            first_read: Default::default(),
            log,
        };
        c.power_up();
        c
    }

    pub(crate) fn restore_volatile(&mut self, old: &Self, keep_locks: bool, latch: bool) {
        if keep_locks {
            self.sw_lock = old.sw_lock;
            self.critical = old.critical;
            self.key_valid = old.key_valid;
            self.keys = old.keys.clone();
            self.usr = old.usr;
            self.bridge = old.bridge.clone();
            self.debugen = old.debugen;
            self.debugen_lock = old.debugen_lock;
            self.archsel = old.archsel;
            self.other.clone_from(&old.other);
            self.injection = old.injection;
            self.read_fault = old.read_fault;
        }
        self.bootdis = old.bootdis;
        if latch {
            self.latch_bootdis_on_core_power_down();
        }
    }

    /// Apply just the OTP BOOTDIS latch effect of core power down.
    pub fn latch_bootdis_on_core_power_down(&mut self) {
        self.bootdis = (self.bootdis & BOOTDIS_NOW) | ((self.bootdis & BOOTDIS_NEXT) >> 1);
    }

    /// The OTP power-up sequence: critical flags, key validity and the
    /// page locks load from the array.
    pub fn power_up(&mut self) {
        let crit1 = vote3of8(&self.rows[CRIT1_ROW..CRIT1_ROW + 8]);
        let crit0 = vote3of8(&self.rows[CRIT0_ROW..CRIT0_ROW + 8]);
        self.critical = (crit1 & 0x7F) | ((crit0 & 0x3) << 16);
        self.key_valid = 0;
        for k in 0..6 {
            // KEYn_VALID rows are RBIT-3 in one row: bit 0 of each byte.
            if vote3(self.rows[KEY1_VALID_ROW + k]) & 1 != 0 {
                self.key_valid |= 1 << (k + 1);
            }
        }
        for page in 0..64 {
            self.sw_lock[page] = vote3(self.rows[PAGE0_LOCK0_ROW + 2 * page + 1]) & 15;
        }
        self.keys.load(&self.rows, self.key_valid);
        self.usr = 1;
        self.bridge = Default::default();
        self.injection = None;
        self.read_fault = None;
    }

    #[cfg(test)]
    pub fn critical(&self) -> u32 {
        self.critical
    }

    #[cfg(test)]
    pub fn sw_lock(&self, page: usize) -> u32 {
        self.sw_lock[page]
    }

    fn note(&self, cycle: u64, text: String) {
        self.log
            .lock()
            .unwrap()
            .push((cycle, format!("OTP: {text}")));
    }

    fn check_read(&mut self, row: usize, guarded: bool, ctx: &mut MmioCtx) -> bool {
        if !self.readable(row, ctx.nonsecure) {
            self.denied_reads += 1;
            self.bridge.intr |= if ctx.nonsecure { 16 } else { 8 };
            if !guarded {
                return false;
            }
        } else if guarded && self.read_fault == Some(row) {
            self.read_fault = None;
        } else {
            return true;
        }
        self.faults += 1;
        self.event(ctx.cycle, ctx.master, row, Phase::ReadFault);
        ctx.bus_fault();
        false
    }

    fn seen(&mut self, row: usize, view: u8, cycle: u64) {
        if self.first_read.insert((row, view)) && self.first_read.len() <= 400 {
            let name = ["ECC", "raw", "ECC guarded", "raw guarded"][view as usize];
            self.note(cycle, format!("first {name} read of row {row:#05x}"));
        }
    }

    /// A data-aperture read. `offset` is from 0x4013_0000.
    fn data_read(&mut self, offset: u32, size: u8, ctx: &mut MmioCtx) -> u32 {
        let view = (offset >> 14) as u8; // 0 ECC, 1 raw, 2 ECC guarded, 3 raw guarded
        let guarded = view >= 2;
        let off = offset & 0x3FFF;
        if self.usr != 1 {
            self.bridge.intr |= 4;
            // DCTRL clear: the USER interface belongs to SBPI.
            self.faults += 1;
            ctx.bus_fault();
            return 0;
        }
        if view & 1 == 1 {
            let row = (off / 4) as usize;
            self.seen(row, view, ctx.cycle);
            let v = if self.check_read(row, guarded, ctx) {
                self.rows[row] & 0xff_ffff
            } else if guarded {
                0
            } else {
                u32::MAX
            };
            return v >> ((offset & 3) * 8);
        }
        // ECC view: row r at byte 2r; a word covers rows r, r+1.
        let first = (off / 2) as usize;
        let nrows = if size == 4 { 2 } else { 1 };
        let mut v = 0u32;
        for k in 0..nrows {
            let row = first + k;
            if row >= ROWS {
                break;
            }
            self.seen(row, view, ctx.cycle);
            if !self.check_read(row, guarded, ctx) {
                return if guarded { 0 } else { u32::MAX };
            }
            let (d, ecc) = ecc_decode(self.rows[row]);
            if ecc == Ecc::Uncorrectable && guarded {
                self.faults += 1;
                ctx.bus_fault();
                return 0;
            }
            v |= (d as u32) << (16 * k);
        }
        if size == 1 && off & 1 != 0 {
            v >>= 8;
        }
        v
    }

    fn ctrl_read(&mut self, offset: u32) -> u32 {
        match offset & !3 {
            o @ 0x000..=0x0FC => self.sw_lock[(o / 4) as usize],
            o @ 0x114..=0x120 => std::mem::take(&mut self.bridge.rdata[((o - 0x114) / 4) as usize]),
            0x124 => self.bridge.status,
            0x128 => self.usr,
            0x12C => 0x0F,      // DBG: PSM_DONE | BOOT_DONE | ROSC_UP_SEEN | ROSC_UP
            0x138..=0x144 => 0, // CRT_KEY_Wn: write-only
            0x148 => self.critical,
            0x14C => self.key_valid,
            0x150 => self.debugen,
            0x154 => self.debugen_lock,
            0x158 => self.archsel,
            0x15C => 0, // ARCHSEL_STATUS: both Arm
            0x160 => self.bootdis,
            0x164 => self.bridge.intr,
            0x168 => self.bridge.inte,
            0x16c => self.bridge.intf,
            0x170 => self.bridge.masked(),
            o => *self.other.get(&o).unwrap_or(&0),
        }
    }

    fn ctrl_write(
        &mut self,
        offset: u32,
        value: u32,
        alias: u32,
        cycle: u64,
        master: Option<rp2350_emu::observe::Master>,
    ) {
        let rmw = |old: u32| {
            let mut v = old;
            apply_alias_rmw(&mut v, value, alias);
            v
        };
        match offset & !3 {
            o @ 0x000..=0x0FC => {
                // Locks only advance: writes OR in.
                let i = (o / 4) as usize;
                let before = self.sw_lock[i];
                self.sw_lock[i] |= rmw(before) & 0xF;
                if self.sw_lock[i] != before {
                    self.event(cycle, master, i * 64, Phase::Locked);
                    self.note(
                        cycle,
                        format!("SW_LOCK{i} {before:#x} -> {:#x}", self.sw_lock[i]),
                    );
                }
            }
            0x100 => {
                let v = rmw(0);
                if v & (1 << 30) != 0 {
                    self.bridge.dispatch(v, self.usr, master);
                }
            }
            o @ 0x104..=0x110 => {
                let w = &mut self.bridge.wdata[((o - 0x104) / 4) as usize];
                *w = rmw(*w);
            }
            0x124 => self.bridge.status &= !(value & 0x111),
            0x128 => {
                self.usr = rmw(self.usr) & 0x11;
                if self.usr != 0
                    && let Some((row, source)) = self.bridge.cancel()
                {
                    self.bridge.intr |= 2;
                    self.event(cycle, source, row, Phase::Interrupted);
                }
            }
            o @ 0x138..=0x144 => self.keys.enter(((o - 0x138) / 4) as usize, rmw(0)),
            0x164 => self.bridge.intr &= !(value & 0x1e),
            0x168 => self.bridge.inte = rmw(self.bridge.inte) & 31,
            0x16c => self.bridge.intf = rmw(self.bridge.intf) & 31,
            0x170 => {}
            0x150 => {
                let v = rmw(self.debugen) & 0x10F;
                self.debugen = (v & !self.debugen_lock) | (self.debugen & self.debugen_lock);
            }
            0x154 => self.debugen_lock |= rmw(self.debugen_lock) & 0x10F,
            0x158 => self.archsel = rmw(self.archsel) & 3,
            0x160 => {
                // BOOTDIS: NOW is W1C, NEXT sets.
                let v = rmw(self.bootdis);
                self.bootdis = (self.bootdis & !(value & BOOTDIS_NOW)) | (v & BOOTDIS_NEXT);
            }
            o => {
                let old = *self.other.get(&o).unwrap_or(&0);
                self.other.insert(o, rmw(old));
            }
        }
    }
}

pub type SharedOtp = Arc<Mutex<OtpCore>>;

/// The controller block at 0x4012_0000.
pub struct OtpCtrl(pub SharedOtp);
/// The four data apertures at 0x4013_0000.
pub struct OtpData(pub SharedOtp);

impl MmioDevice for OtpCtrl {
    fn tick(&mut self, clocks: u32, ctx: &mut MmioCtx) {
        let mut otp = self.0.lock().unwrap();
        otp.advance(clocks, ctx.cycle);
        if otp.bridge.masked() != 0 {
            ctx.raise_irqs |= 1 << 38;
        }
    }
    fn read(&mut self, offset: u32, _size: u8, ctx: &mut MmioCtx) -> u32 {
        if ctx.nonsecure && matches!(offset,0x100..=0x12b | 0x164..=0x173) {
            ctx.bus_fault();
            return 0;
        }
        self.0.lock().unwrap().ctrl_read(offset) >> ((offset & 3) * 8)
    }
    fn write(&mut self, offset: u32, value: u32, size: u8, alias: u32, ctx: &mut MmioCtx) {
        // APB narrow writes replicate over the full register (DS-3 §2.1).
        let mut v = match size {
            1 => (value & 255) * 0x01010101,
            2 => (value & 65535) * 0x10001,
            _ => value,
        };
        if ctx.nonsecure {
            // DS-3 Table 1452. No NS SBPI or debug control model.
            if offset >= 0x100 {
                ctx.bus_fault();
                return;
            }
            v &= 0xc;
        }
        self.0
            .lock()
            .unwrap()
            .ctrl_write(offset, v, alias, ctx.cycle, ctx.master);
    }
}

impl MmioDevice for OtpData {
    fn read(&mut self, offset: u32, size: u8, ctx: &mut MmioCtx) -> u32 {
        self.0.lock().unwrap().data_read(offset, size, ctx)
    }
    fn write(&mut self, _: u32, _: u32, _: u8, _: u32, ctx: &mut MmioCtx) {
        self.0.lock().unwrap().faults += 1;
        ctx.bus_fault();
    }
}

// ---------------------------------------------------------------------------
// Backing file
// ---------------------------------------------------------------------------

/// Synthetic chip ID and DS-3 §13.5.5 factory locks. Existing images load verbatim.
pub fn factory_rows(serial: [u8; 8]) -> Vec<u32> {
    let mut rows = vec![0u32; ROWS];
    for (i, pair) in serial.chunks(2).enumerate() {
        rows[CHIPID0_ROW + i] = ecc_encode(u16::from_le_bytes([pair[0], pair[1]]));
    }
    for (page, lock) in [(0, 0x15), (1, 4), (2, 4), (62, 4), (63, 0x14)] {
        rows[PAGE0_LOCK0_ROW + page * 2 + 1] = lock * 0x010101;
    }
    rows
}

pub fn load_rows(path: &Path, serial: [u8; 8]) -> Result<(Vec<u32>, bool), String> {
    if !path.exists() {
        return Ok((factory_rows(serial), true));
    }
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if b.len() != ROWS * 4 {
        return Err(format!(
            "{}: {} bytes, expected {}",
            path.display(),
            b.len(),
            ROWS * 4
        ));
    }
    Ok((
        b.chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect(),
        false,
    ))
}

pub fn save_rows(path: &Path, rows: &[u32]) -> Result<(), String> {
    let b: Vec<u8> = rows.iter().flat_map(|r| r.to_le_bytes()).collect();
    std::fs::write(path, b).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
#[path = "otp_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "otp_sbpi_tests.rs"]
mod sbpi_tests;

#[cfg(test)]
#[path = "otp_lock_tests.rs"]
mod lock_tests;
