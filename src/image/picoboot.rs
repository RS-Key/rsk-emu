// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Data stage of a PICOBOOT read on the RP2350 ROM's bulk endpoints.

use crate::usbip::Urb;

const COMMAND: u8 = 3;
const RESPONSE: u8 = 4;
const IF_RESET: u8 = 0x41;
const READ: u8 = 0x84;
const GET_INFO: u8 = 0x8b;
const MAGIC: u32 = 0x431f_d10b;
const COMMAND_SIZE: usize = 32;
const PACKET: usize = 64;
const WINUSB_BUFFER: usize = 512;

#[derive(Default)]
pub(super) struct Read {
    remaining: usize,
}

impl Read {
    pub(super) fn submit(&mut self, urb: &Urb) -> usize {
        match (urb.ep, urb.dir_in) {
            (COMMAND, false) => self.remaining = read_len(&urb.out).unwrap_or_default(),
            (0, _) if matches!(urb.setup, [0x41, IF_RESET, ..]) => self.remaining = 0,
            (RESPONSE, true) => {
                let left = self.remaining;
                self.remaining = left.saturating_sub(urb.want);
                // WinUSB over usbip-win2 can round the receive buffer up to
                // 512 bytes. The ROM ends a full-packet read without a ZLP.
                if left > 0
                    && left.is_multiple_of(PACKET)
                    && urb.want > left
                    && urb.want - left < WINUSB_BUFFER
                    && urb.want.is_multiple_of(WINUSB_BUFFER)
                {
                    return left;
                }
            }
            _ => {}
        }
        urb.want
    }

    pub(super) fn abort(&mut self, ep: u8) {
        if matches!(ep, COMMAND | RESPONSE) {
            self.remaining = 0;
        }
    }
}

fn read_len(data: &[u8]) -> Option<usize> {
    // pico-sdk boot/picoboot.h, struct picoboot_cmd (little endian).
    if data.len() != COMMAND_SIZE || !data.starts_with(&MAGIC.to_le_bytes()) {
        return None;
    }
    let length = data.get(12..16)?;
    match data.get(8..10)? {
        [READ, 8] if data.get(20..24)? == length => {}
        [GET_INFO, 16] => {}
        _ => return None,
    }
    usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()
}

#[cfg(test)]
#[path = "picoboot_tests.rs"]
mod tests;
