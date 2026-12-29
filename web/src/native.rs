// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Native button key. Drive the firmware's CTAP dispatcher directly on the worker.

use super::{
    Call, Outcome, State,
    host::{Host, Packet},
    store,
};
use rsk_crypto::{Device, HmacDrbg};
use rsk_fido::{Confirm, FidoState, Presence, UserPresence};
use wasm_bindgen::prelude::*;

struct Random(HmacDrbg);
impl rsk_sdk::Rng for Random {
    fn fill(&mut self, out: &mut [u8]) {
        self.0.fill(out);
    }
}

struct Button(bool);
impl UserPresence for Button {
    fn request(&mut self, _: Confirm<'_>) -> Presence {
        if std::mem::take(&mut self.0) {
            Presence::Confirmed
        } else {
            Presence::Declined
        }
    }
}

#[wasm_bindgen]
pub struct Native {
    host: Host,
    flash: store::FlashFile,
    fs: rsk_fs::Fs<store::EmuStore>,
    rng: Random,
    state: FidoState,
    serial: [u8; 8],
    pending: Option<Vec<u8>>,
    boot: web_time::Instant,
}

#[wasm_bindgen]
impl Native {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: &[u8], serial: &[u8], bytes: Option<Vec<u8>>) -> Result<Native, String> {
        let serial = serial.try_into().map_err(|_| "invalid chip ID")?;
        if seed.len() != 48 {
            return Err("invalid entropy length".into());
        }
        let mut rng = Random(HmacDrbg::new(seed));
        let mut epoch = [0; 16];
        rng.0.fill(&mut epoch);
        let flash = store::FlashFile::restore(bytes)?;
        let mut fs = rsk_fs::Fs::new(store::mount(flash.clone(), &serial, epoch));
        fs.scan();
        let dev = Device {
            serial_id: &serial,
            serial_hash: &rsk_crypto::sha256(&serial),
            otp_key: None,
            latched: false,
        };
        rsk_fido::seed::ensure_seed(&dev, &mut fs, &mut rng)
            .map_err(|e| format!("Native seed: {e:?}"))?;
        let mut state = FidoState::new();
        state.ensure_initialized(&mut rng);
        Ok(Self {
            host: Host::default(),
            flash,
            fs,
            rng,
            state,
            serial,
            pending: None,
            boot: web_time::Instant::now(),
        })
    }
    pub fn flash(&self) -> Vec<u8> {
        self.flash.bytes()
    }
    #[wasm_bindgen(getter)]
    pub fn state(&self) -> State {
        if self.pending.is_some() {
            State::Asking
        } else {
            State::Ready
        }
    }
    pub fn start(&mut self, call: Call, scalar: &[u8]) -> Result<(), String> {
        let first = self.host.begin(
            call.0,
            scalar.try_into().map_err(|_| "invalid scalar length")?,
        )?;
        self.advance(first, false);
        Ok(())
    }
    pub fn approve(&mut self) {
        if let Some(message) = self.pending.take() {
            self.advance(message, true);
        }
    }
    pub fn cancel(&mut self) {
        self.pending = None;
        self.host.unplugged();
    }
    pub fn packet(&mut self) -> Option<Packet> {
        self.host.packets.pop_front()
    }
    pub fn outcome(&mut self) -> Option<Outcome> {
        let mut result = Outcome::from(self.host.outcome()?);
        result.shared = self.host.shared.take();
        Some(result)
    }
}
impl Native {
    fn advance(&mut self, mut message: Vec<u8>, mut approved: bool) {
        loop {
            // The synchronous applet cannot wait for the next browser event.
            // Suspend before the final command, never during a silent probe.
            if self.host.needs_button() && !approved {
                self.pending = Some(message);
                break;
            }
            let dev = Device {
                serial_id: &self.serial,
                serial_hash: &rsk_crypto::sha256(&self.serial),
                otp_key: None,
                latched: false,
            };
            let mut button = Button(std::mem::take(&mut approved));
            let mut ctx = rsk_fido::Ctx {
                dev,
                fs: &mut self.fs,
                rng: &mut self.rng,
                state: &mut self.state,
                now_ms: self.boot.elapsed().as_millis() as u64,
                presence: &mut button,
            };
            let mut reply = vec![0; rsk_fido::consts::MAX_MSG_SIZE as usize];
            let n = rsk_fido::process_cbor(&mut ctx, &message, &mut reply);
            reply.truncate(n);
            let Some(next) = self.host.reply(&mut reply) else {
                break;
            };
            message = next;
        }
    }
}
