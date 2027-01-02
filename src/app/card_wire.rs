// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Host CCID framing shared by the browser host controller and local USB/IP.
use rsk_usb::ccid::{CCID_DATA_BLOCK_RET, CCID_POWER_ON, HEADER, MAX_CCID_MSG, STATUS_TIMEEXT};

const CCID_XFR_BLOCK: u8 = 0x6f;

#[derive(Default)]
pub(crate) struct Card {
    seq: u8,
    powered: bool,
    pending: Option<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Wait,
    Send(Vec<u8>),
    Done(Vec<u8>),
}

impl Card {
    pub fn start(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        if data.len() < 4 || data.len() > MAX_CCID_MSG - HEADER {
            return Err("Invalid APDU length".into());
        }
        if self.powered {
            return self.frame(CCID_XFR_BLOCK, data);
        }
        self.pending = Some(data.to_vec());
        self.frame(CCID_POWER_ON, &[])
    }
    fn frame(&mut self, op: u8, data: &[u8]) -> Result<Vec<u8>, String> {
        self.seq = self.seq.wrapping_add(1);
        let mut frame = vec![op];
        frame.extend_from_slice(
            &u32::try_from(data.len())
                .map_err(|_| "APDU too long")?
                .to_le_bytes(),
        );
        frame.extend_from_slice(&[0, self.seq, 0, 0, 0]);
        frame.extend_from_slice(data);
        Ok(frame)
    }
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Step, String> {
        let [
            CCID_DATA_BLOCK_RET,
            a,
            b,
            c,
            d,
            0,
            seq,
            status,
            error,
            chain,
            data @ ..,
        ] = bytes
        else {
            return Err("Invalid CCID data block".into());
        };
        if *seq != self.seq
            || bytes.len() > MAX_CCID_MSG
            || u32::from_le_bytes([*a, *b, *c, *d]) as usize != data.len()
        {
            return Err("Unexpected CCID sequence or size".into());
        }
        if status & 0xc0 == STATUS_TIMEEXT {
            return Ok(Step::Wait);
        }
        if status & 0xc0 != 0 || *chain != 0 {
            self.powered = false;
            return Err(format!(
                "CCID status {status:02X}, error {error:02X}, chain {chain}"
            ));
        }
        if let Some(mut apdu) = self.pending.take() {
            self.powered = true;
            return self
                .frame(CCID_XFR_BLOCK, &rsk_secret::WipeGuard::new(&mut apdu))
                .map(Step::Send);
        }
        if data.len() < 2 {
            return Err("APDU response has no status".into());
        }
        Ok(Step::Done(data.to_vec()))
    }
}
impl Drop for Card {
    fn drop(&mut self) {
        if let Some(apdu) = &mut self.pending {
            let _wipe = rsk_secret::WipeGuard::new(apdu);
        }
    }
}

#[cfg(test)]
#[path = "card_wire_tests.rs"]
mod tests;
