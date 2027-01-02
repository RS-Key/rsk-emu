// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! DS-3 §13.5. Hard values are sampled at OTP reset. Key matches remain live.
use super::*;

const FIRST_KEY: usize = 0xf48;
const KEY_ROWS: usize = 8;
const KEYS: usize = 6;

#[derive(Clone)]
pub(super) struct Keys {
    entered: [u32; 4],
    stored: [Option<[u32; 4]>; KEYS],
    selectors: [u8; 64],
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            entered: [0; 4],
            stored: [None; KEYS],
            selectors: [0; 64],
        }
    }
}

impl Keys {
    pub(super) fn load(&mut self, rows: &[u32], valid: u32) {
        *self = Self::default();
        for (page, sel) in self.selectors.iter_mut().enumerate() {
            *sel = vote3(rows[PAGE0_LOCK0_ROW + 2 * page]) as u8 & 0x7f;
        }
        for (i, key) in self.stored.iter_mut().enumerate() {
            if valid & (2 << i) == 0 {
                continue;
            }
            let base = FIRST_KEY + i * KEY_ROWS;
            let mut words = [0; 4];
            let mut correct = true;
            for n in 0..KEY_ROWS {
                let (d, ecc) = ecc_decode(rows[base + n]);
                correct &= ecc != Ecc::Uncorrectable;
                words[n / 2] |= u32::from(d) << (16 * (n % 2));
            }
            if correct {
                *key = Some(words);
            }
        }
    }
    pub(super) fn enter(&mut self, word: usize, value: u32) {
        self.entered[word] = value;
    }
    fn matches(&self, index: u8) -> bool {
        (1..=6).contains(&index)
            && self.entered != [0; 4]
            && self.stored[usize::from(index - 1)] == Some(self.entered)
    }
    fn level(&self, page: usize) -> u32 {
        let config = self.selectors[page];
        let write = config & 7;
        let read = (config >> 3) & 7;
        if (write == 0 && read == 0) || self.matches(write) {
            0
        } else if self.matches(read) || config & 64 == 0 {
            1
        } else {
            3
        }
    }
}
impl OtpCore {
    fn hidden(&self, row: usize) -> bool {
        (FIRST_KEY..FIRST_KEY + KEYS * KEY_ROWS).contains(&row)
            && self.key_valid & (2 << ((row - FIRST_KEY) / KEY_ROWS)) != 0
    }

    pub(super) fn readable(&self, row: usize, nonsecure: bool) -> bool {
        let page = row / 64;
        let lock = (self.sw_lock[page] >> if nonsecure { 2 } else { 0 }) & 3;
        (row >= PAGE0_LOCK0_ROW || lock < 2) && !self.hidden(row) && self.keys.level(page) < 2
    }

    pub(super) fn writable(&self, row: usize) -> bool {
        // RP2350-E28: key permissions use the containing page even for lock words.
        let owner = if row >= PAGE0_LOCK0_ROW {
            (row - PAGE0_LOCK0_ROW) / 2
        } else {
            row / 64
        };
        self.sw_lock[owner] & 3 == 0 && !self.hidden(row) && self.keys.level(row / 64) == 0
    }
}
