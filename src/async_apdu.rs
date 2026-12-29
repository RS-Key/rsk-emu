// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! A poll may arrive while the device thread is in a synchronous applet.
//! The mutex protects the handoff only. Never hold it through dispatch.

use crate::signals::{SCOPE_CCID, Signals};
use rsk_device::async_apdu::{Action, Channel, ID_LEN, Outcome, Prompt, Reply, Target};
use rsk_sdk::{Rng, Sw};
use rsk_secret::Secret;
use std::sync::MutexGuard;
use std::time::Instant;

const MAX_APDU: usize = rsk_usb::ccid::MAX_CCID_MSG - rsk_usb::ccid::HEADER;

pub struct Card {
    start: Instant,
    channel: Channel,
    response: Secret<Vec<u8>>,
    pending: bool,
    cancelled: bool,
    reset: bool,
    clear_tail: bool,
    prompt: Prompt,
    outcome: Outcome,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            channel: Channel::new(),
            response: Secret::new(Vec::new()),
            pending: false,
            cancelled: false,
            reset: false,
            clear_tail: false,
            prompt: Prompt::Presence,
            outcome: Outcome::Completed,
        }
    }
}

impl Signals {
    pub fn card(&self) -> MutexGuard<'_, Card> {
        self.card.lock().expect("CCID exchange mutex poisoned")
    }

    pub fn control(&self, raw: &mut [u8]) -> Option<Vec<u8>> {
        let mut card = self.card();
        if !card.pending {
            return None;
        }
        let now = card.now();
        card.expire();
        if card.reset || card.clear_tail {
            // The next command must see the worker's post-cancellation state.
            return None;
        }
        let prompt = self.up_pending_for(SCOPE_CCID).then_some(card.prompt);
        let reply = match card.channel.route(raw, raw.len(), now, prompt) {
            Action::Reply(r) => r,
            Action::Cancel => {
                card.cancelled = true;
                Reply::Cancelling
            }
            Action::Prepare | Action::Execute(_) | Action::Blocking => {
                Reply::Error(Sw::CONDITIONS_NOT_SATISFIED)
            }
        };
        Some(card.render(reply))
    }
}

impl Card {
    fn now(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn expire(&mut self) {
        let ctap = self.channel.ctap_active();
        if self.channel.expire(self.now()) {
            if ctap {
                self.cancel_ctap();
            } else {
                self.revoke();
            }
        }
    }

    fn cancel_ctap(&mut self) {
        self.response.wipe();
        self.cancelled = self.pending;
        self.clear_tail = true;
    }

    pub fn clear_tail(&mut self) -> bool {
        std::mem::take(&mut self.clear_tail)
    }

    pub fn revoke(&mut self) {
        self.channel.select(Target::None);
        self.response.wipe();
        self.cancelled = self.pending;
        self.reset = true;
    }

    pub fn occupied(&self) -> bool {
        self.pending || self.channel.occupied()
    }

    pub fn reset_due(&mut self) -> bool {
        self.expire();
        std::mem::take(&mut self.reset)
    }

    pub fn cancelled(&mut self) -> bool {
        self.expire();
        self.cancelled
    }

    pub fn set_prompt(&mut self, prompt: Prompt) {
        self.prompt = prompt;
    }

    pub fn set_outcome(&mut self, outcome: Outcome) {
        if self.pending {
            self.outcome = outcome;
        }
    }

    pub fn receipt(&mut self) -> Vec<u8> {
        self.render(self.channel.receipt())
    }

    pub fn render(&mut self, reply: Reply) -> Vec<u8> {
        if reply == Reply::CtapCancelled {
            self.cancel_ctap();
        }
        let mut data = vec![0; MAX_APDU];
        let n = reply
            .write(&mut data, self.response.expose_mut())
            .expect("bounded CCID reply");
        data.truncate(n);
        data
    }

    pub fn prepare(&mut self, data: &[u8], rng: &mut impl Rng) -> Vec<u8> {
        let mut nonce = Secret::<[u8; ID_LEN]>::zeroed();
        rng.fill(nonce.expose_mut());
        let mut output = vec![0; ID_LEN];
        match self
            .channel
            .prepare(data, self.now(), nonce.expose(), &mut output)
        {
            Ok(()) => {
                output.extend(Sw::OK.to_bytes());
                output
            }
            Err(sw) => sw.to_bytes().to_vec(),
        }
    }

    pub fn route(&mut self, data: &mut [u8], len: usize, display: bool) -> Action {
        let result = self.channel.route(data, len, self.now(), None);
        if matches!(result, Action::Execute(_)) {
            self.pending = true;
            self.outcome = Outcome::Completed;
            self.prompt = if display {
                Prompt::Confirmation
            } else {
                Prompt::Presence
            };
        }
        result
    }

    pub fn select(&mut self, target: Target) {
        if !self.reset {
            self.channel.select(target);
        }
    }

    pub fn finish(&mut self, data: &[u8]) {
        self.expire();
        if self.channel.finish(data, self.now(), self.outcome) {
            self.response = Secret::new(data.to_vec());
        }
        self.pending = false;
        self.cancelled = false;
    }
}
