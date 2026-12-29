// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! A control reply is never an applet reply. Keep the opaque id and even
//! partially assembled responses out of the live inspector.

use super::*;
use rsk_device::async_apdu::{ID_LEN, Outcome, Prompt};

pub(super) fn name(op: Option<Operation>) -> &'static str {
    match op {
        Some(Operation::Capabilities) => "Async capabilities",
        Some(Operation::Prepare) => "Async prepare",
        Some(Operation::Execute) => "Async execute",
        Some(Operation::Poll) => "Async poll",
        Some(Operation::Cancel) => "Async cancel",
        Some(Operation::Continue) => "Async continue",
        None => "Unknown async command",
    }
}

pub(super) fn result(op: Option<Operation>, body: &[u8]) -> String {
    use Operation::*;
    let unknown = "Unknown async response";
    match (op, body) {
        (Some(Capabilities), [b'R', b'K', 1, _, available, limits @ ..]) if limits.len() == 10 => {
            match available {
                0 => "Unavailable",
                1 => "Available",
                _ => unknown,
            }
        }
        (Some(Prepare | Continue), id) if id.len() == ID_LEN => "Prepared",
        (Some(Execute | Poll | Cancel), [1, 0]) => "Processing",
        (Some(Poll | Cancel), [1, 2]) => "Cancellation requested",
        (Some(Poll | Cancel), [kind, 1]) => match *kind {
            n if n == Prompt::Presence as u8 => "Waiting for button",
            n if n == Prompt::Confirmation as u8 => "Waiting for confirmation",
            n if n == Prompt::Pin as u8 => "Waiting for PIN",
            _ => unknown,
        },
        (Some(Poll | Cancel), [kind, flags @ (0 | 4), hi, lo, data @ ..]) => {
            let total = usize::from(u16::from_be_bytes([*hi, *lo]));
            if total < 2
                || data.is_empty()
                || data.len() > total
                || *flags == 4 && data.len() == total
            {
                return unknown.into();
            }
            let cause = match *kind {
                n if n == Outcome::Completed as u8 => "Applet returned",
                n if n == Outcome::Declined as u8 => "Declined",
                n if n == Outcome::TimedOut as u8 => "Timed out",
                n if n == Outcome::Cancelled as u8 => "Cancelled",
                _ => return unknown.into(),
            };
            if *flags == 4 {
                return format!("{cause}, more data");
            }
            cause
        }
        _ => unknown,
    }
    .into()
}
