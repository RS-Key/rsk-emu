// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! One in-flight exchange per virtual bus. An abandoned operation must drain
//! before another request can use the same channel.
use super::card_wire::{Card, Step};
use super::link::Link;
use rsk_emu_chip::hc::{Completion, Hc, Outcome, Transfer};
use rsk_usb::ccid::MAX_CCID_MSG;

enum Pending {
    Hid,
    Card { id: u64, input: bool },
}

#[derive(Default)]
pub struct Direct {
    pub bcd: Option<u16>,
    pub endpoints: Option<(u8, u8)>,
    card: Card,
    pending: Option<Pending>,
    pub result: Option<Result<Vec<u8>, String>>,
}
impl Direct {
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.result.is_some()
    }
    pub fn hid(&self) -> bool {
        matches!(self.pending, Some(Pending::Hid))
    }
    pub fn start(
        &mut self,
        link: &Link,
        hc: &mut Hc,
        apdu: bool,
        data: &[u8],
    ) -> Result<(), String> {
        if self.busy() {
            return Err("An exchange is still in progress".into());
        }
        if apdu {
            let frame = self.card.start(data)?;
            self.transfer(hc, Some(frame))?;
        } else {
            if data.is_empty() || data.len() > rsk_usb::ctaphid::CTAP_MAX_MESSAGE {
                return Err("Invalid CTAPHID message length".into());
            }
            link.send(hc, data);
            self.pending = Some(Pending::Hid);
        }
        Ok(())
    }
    fn transfer(&mut self, hc: &mut Hc, bytes: Option<Vec<u8>>) -> Result<(), String> {
        let (out, inn) = self.endpoints.ok_or("No CCID interface")?;
        let input = bytes.is_none();
        let id = hc.submit(Transfer {
            ep: if input { inn } else { out },
            dir_in: input,
            setup: [0; 8],
            out: bytes.unwrap_or_default(),
            want: if input { MAX_CCID_MSG } else { 0 },
        });
        self.pending = Some(Pending::Card { id, input });
        Ok(())
    }
    pub fn finish(&mut self, result: Result<Vec<u8>, String>) {
        self.pending = None;
        self.result = Some(result);
    }
    pub fn completed(&mut self, hc: &mut Hc, done: &Completion) -> bool {
        let Some(Pending::Card { id, input }) = self.pending else {
            return false;
        };
        if done.id != id {
            return false;
        }
        let result = match &done.outcome {
            Outcome::Done(_) if !input => self.transfer(hc, None),
            Outcome::Done(data) => match self.card.receive(data) {
                Ok(Step::Wait) => self.transfer(hc, None),
                Ok(Step::Send(bytes)) => self.transfer(hc, Some(bytes)),
                Ok(Step::Done(bytes)) => {
                    self.finish(Ok(bytes));
                    Ok(())
                }
                Err(why) => Err(why),
            },
            _ => Err("CCID transfer stopped".into()),
        };
        if let Err(why) = result {
            self.finish(Err(why));
        }
        true
    }
}
