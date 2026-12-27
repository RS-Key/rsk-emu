// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// Both workers serve a full RGB565 frame over a line-oriented socket.
pub fn push_pixel(out: &mut String, pixel: u16) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for b in pixel.to_be_bytes() {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 15)]));
    }
}

// A quick tap may end between controller polls. Latch it for one sample
// at most, without extending the original deadline.
#[derive(Default, PartialEq, Eq)]
pub enum Contact {
    #[default]
    Fresh,
    Seen,
    Lifting,
}

impl Contact {
    pub fn lift(&mut self) -> bool {
        std::mem::replace(self, Self::Lifting) == Self::Seen
    }
    pub fn sample(&mut self) -> bool {
        if *self == Self::Lifting {
            return true;
        }
        *self = Self::Seen;
        false
    }
}
