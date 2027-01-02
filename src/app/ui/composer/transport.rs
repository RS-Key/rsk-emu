// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(super) struct Transport {
    bus: Option<usb::Bus>,
    opening: Option<Job<usb::Bus>>,
    waiting: Option<Job<(usb::Bus, Vec<u8>)>>,
    cancel: Option<usb::Cancel>,
    id: u32,
}

#[cfg(not(target_arch = "wasm32"))]
impl Transport {
    pub fn connected(&self) -> bool {
        self.bus.is_some() || self.waiting.is_some()
    }
    pub fn opening(&self) -> bool {
        self.opening.is_some()
    }
    pub fn open(&mut self, ctx: &egui::Context, path: &Path, status: &Value) -> Result<()> {
        ensure!(
            status["host"] == false && status["transport"] == "usbip",
            "Use Export only (USB/IP) for the built-in client. A system client owns this key."
        );
        ensure!(
            status["usb"] != true,
            "Another USB client is using this key"
        );
        let port = u16::try_from(
            status["export_port"]
                .as_u64()
                .context("No active virtual USB export")?,
        )?;
        let owner = status["session"]
            .as_str()
            .context("No active session")?
            .to_owned();
        let path = path.to_owned();
        self.opening = Some(Job::spawn(ctx, move || {
            usb::Bus::connect(&path, &owner, port)
        }));
        Ok(())
    }
    pub fn send(
        &mut self,
        ctx: &egui::Context,
        _session: u32,
        id: u32,
        apdu: bool,
        mut data: Vec<u8>,
        timeout: Duration,
    ) -> Result<()> {
        let mut bus = self
            .bus
            .take()
            .context("Connect to the virtual key first")?;
        self.id = id;
        self.cancel = Some(bus.cancellation()?);
        self.waiting = Some(Job::spawn(ctx, move || {
            let reply = bus.exchange(apdu, &rsk_secret::WipeGuard::new(&mut data), timeout)?;
            Ok((bus, reply))
        }));
        Ok(())
    }
    pub fn poll(&mut self, bcd: &mut Option<u16>) -> Option<Result<(u32, Vec<u8>)>> {
        if let Some(result) = Job::take(&mut self.opening) {
            match result {
                Ok(bus) => {
                    *bcd = Some(bus.bcd);
                    self.bus = Some(bus);
                }
                Err(e) => return Some(Err(e)),
            }
        }
        let result = Job::take(&mut self.waiting)?;
        if result.is_err() {
            *bcd = None;
        }
        self.cancel = None;
        Some(result.map(|(bus, data)| {
            self.bus = Some(bus);
            (self.id, data)
        }))
    }
    pub fn abort(&mut self, _session: u32, _id: u32) {
        if let Some(cancel) = self.cancel.take() {
            cancel.abort()
        }
        *self = Self::default();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Transport {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.abort()
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(super) struct Transport {
    pub response: Option<Result<(u32, Vec<u8>)>>,
}
#[cfg(target_arch = "wasm32")]
impl Transport {
    pub fn send(
        &mut self,
        _: &egui::Context,
        session: u32,
        id: u32,
        apdu: bool,
        mut data: Vec<u8>,
        _: Duration,
    ) -> Result<()> {
        browser::exchange(session, id, apdu, &rsk_secret::WipeGuard::new(&mut data));
        Ok(())
    }
    pub fn poll(&mut self, _: &mut Option<u16>) -> Option<Result<(u32, Vec<u8>)>> {
        self.response.take()
    }
    pub fn abort(&mut self, session: u32, id: u32) {
        browser::cancel(session, id);
        self.response = None;
    }
}
