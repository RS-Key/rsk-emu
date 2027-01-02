// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! The built-in client only talks to its selected virtual bus.
use super::*;
use std::collections::VecDeque;
mod commands;
mod transport;
#[cfg(not(target_arch = "wasm32"))]
mod usb;
mod webauthn;
use commands::{Draft, Family, Plan, hex};
use transport::Transport;

#[derive(Default, PartialEq, Eq)]
enum Pane {
    #[default]
    Closed,
    Edit,
    Result,
}

struct Flight {
    ceremony: Option<Box<webauthn::Pending>>,
    plan: Plan,
    until: Instant,
    id: u32,
}

#[derive(Default)]
pub(super) struct Client {
    owner: String,
    draft: Draft,
    pane: Pane,
    port: Transport,
    flight: Option<Flight>,
    next: u32,
    after: u64,
    bcd: Option<u16>,
    summary: String,
    detail: String,
    playground: webauthn::Playground,
    confirmation: Option<[u8; 32]>,
    device: u32,
}

fn send_button(ui: &mut Ui, ready: bool) -> bool {
    ui.add_enabled(
        ready,
        egui::Button::new(
            egui::RichText::new("Send")
                .color(tone(ui, ON_ACTION))
                .strong(),
        )
        .fill(tone(ui, PRIMARY))
        .min_size(vec2(122., 36.)),
    )
    .clicked()
}
fn session(status: &Value) -> &str {
    status["session"].as_str().unwrap_or_default()
}
impl Client {
    #[cfg(target_arch = "wasm32")]
    pub fn identity(&mut self, device: u32, bcd: Option<u16>) {
        if self.owner.is_empty() {
            self.owner = device.to_string();
        }
        self.device = device;
        self.bcd = bcd;
    }
    #[cfg(target_arch = "wasm32")]
    pub fn response(&mut self, id: u32, data: Option<Vec<u8>>, message: Option<String>) {
        if self.flight.as_ref().is_some_and(|f| f.id == id) {
            self.port.response = Some(data.map(|bytes| (id, bytes)).ok_or_else(|| {
                anyhow::anyhow!("{}", message.as_deref().unwrap_or("USB transfer failed"))
            }));
        }
    }
    pub fn open(&self) -> bool {
        self.pane != Pane::Closed
    }
    fn visible(&self) -> bool {
        self.open() || self.flight.is_some()
    }
    #[cfg(target_arch = "wasm32")]
    pub(super) fn pending(&self) -> bool {
        self.flight.is_some()
    }
    pub(super) fn cancel(&mut self, reason: &str) {
        if let Some(f) = self.flight.take() {
            self.port.abort(self.device, f.id);
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.bcd = None;
            }
            self.finish(reason.into(), String::new());
        }
    }
    fn finish(&mut self, text: String, detail: String) {
        self.flight = None;
        self.summary = text;
        self.detail = detail;
        self.confirmation = None;
        self.pane = Pane::Result;
    }
    fn send_next(&mut self, ctx: &egui::Context) -> Result<()> {
        let flight = self.flight.as_mut().context("No active request")?;
        self.next = self
            .next
            .checked_add(1)
            .context("Restart the key to continue")?;
        flight.id = self.next;
        let bytes = flight.plan.frames.pop_front().context("No command")?;
        self.port.send(
            ctx,
            self.device,
            flight.id,
            flight.plan.apdu,
            bytes,
            flight.until.saturating_duration_since(Instant::now()),
        )
    }
    fn send(
        &mut self,
        ctx: &egui::Context,
        plan: Plan,
        ceremony: Option<webauthn::Pending>,
        timeout: Duration,
    ) {
        self.summary.clear();
        self.detail.clear();
        self.pane = Pane::Closed;
        self.confirmation = None;
        self.flight = Some(Flight {
            plan,
            ceremony: ceremony.map(Box::new),
            until: Instant::now() + timeout,
            id: 0,
        });
        if let Err(e) = self.send_next(ctx) {
            self.finish(e.to_string(), String::new())
        }
    }
    fn receive(&mut self, ctx: &egui::Context, id: u32, mut message: Vec<u8>) -> Result<()> {
        let message = rsk_secret::WipeGuard::new(&mut message);
        let Some(f) = self.flight.as_mut().filter(|f| f.id == id) else {
            return Ok(());
        };
        let reply = &message[..];
        let label = f.plan.label;
        if let Some(ceremony) = &mut f.ceremony {
            match self.playground.receive(ceremony, reply) {
                Ok(webauthn::Progress::Send(frame)) => {
                    f.plan.frames.push_back(frame);
                    return self.send_next(ctx);
                }
                Ok(webauthn::Progress::Done(detail)) => {
                    self.finish(format!("{} · CTAP 0x00", label), detail)
                }
                Err(e) => self.finish(
                    format!(
                        "{} failed · last CTAP 0x{:02X}",
                        label,
                        reply.first().context("Missing CTAP status")?
                    ),
                    e.to_string(),
                ),
            }
            return Ok(());
        }
        let (success, status) = if f.plan.apdu {
            let [.., a, b] = reply else {
                anyhow::bail!("Incomplete card response")
            };
            ((*a, *b) == (0x90, 0), format!("SW1/SW2 · {a:02X}{b:02X}"))
        } else {
            let code = reply.first().context("Missing CTAP status")?;
            (*code == 0, format!("CTAP · 0x{code:02X}"))
        };
        if success && !f.plan.frames.is_empty() {
            return self.send_next(ctx);
        }
        let detail = if !f.plan.public {
            format!("{} bytes · Payload hidden", reply.len())
        } else if !f.plan.apdu && reply.len() > 1 {
            let mut input = vec![rsk_usb::ctaphid::CTAPHID_CBOR];
            input.extend(reply);
            inspector::packet::diagnostic(&input).unwrap_or_else(|| hex(reply))
        } else {
            hex(reply)
        };
        let title = if success { "Completed" } else { "Rejected" };
        self.finish(format!("{title} · {} · {status}", label), detail);
        Ok(())
    }
    fn poll(&mut self, ctx: &egui::Context, status: &Value) {
        let owner = session(status);
        if self.owner != owner {
            self.cancel("Session replaced");
            *self = Self {
                owner: owner.to_owned(),
                ..Default::default()
            };
        }
        if status["process"] == false || status["bootloader"] == true || status["fault"] == true {
            self.cancel("The key stopped");
            self.port = Transport::default();
            self.bcd = None;
            return;
        }
        if let Some(f) = &self.flight {
            let remaining = f.until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.cancel("Request timed out");
                return;
            }
            wake_after(ctx, remaining);
        }
        if let Some(result) = self.port.poll(&mut self.bcd)
            && let Err(e) = result.and_then(|(id, bytes)| self.receive(ctx, id, bytes))
        {
            self.finish(format!("{e:#}"), String::new());
        }
    }

    fn edit(&mut self, ui: &mut Ui, path: &Path, status: &Value, name: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let ready = self.port.connected();
        #[cfg(target_arch = "wasm32")]
        let ready = {
            let _ = path;
            status["ready"] == true
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !ready {
            if status["host"] == true {
                ui.label("The system owns this key. Create a key with Export only (USB/IP) to use Requests.");
            } else if self.port.opening() {
                ui.spinner();
                ui.label("Connecting to this virtual key…");
            } else if ui.button("Connect to virtual USB").clicked()
                && let Err(e) = self.port.open(ui.ctx(), path, status)
            {
                self.summary = e.to_string();
            }
        } else if ui.button("Release virtual USB").clicked() {
            self.port = Transport::default();
            self.bcd = None;
        }
        if !ready && !self.summary.is_empty() {
            ui.colored_label(tone(ui, AMBER), &self.summary);
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            for family in [
                Family::Ctap,
                Family::WebAuthn,
                Family::OpenPgp,
                Family::Piv,
                Family::Oath,
                Family::Raw,
            ] {
                if ui
                    .selectable_label(self.draft.family == family, family.label())
                    .clicked()
                {
                    self.draft.family(family);
                    self.confirmation = None;
                }
            }
        });
        ui.separator();
        if self.draft.family == Family::WebAuthn {
            match self.playground.edit(ui, ready, name) {
                Ok(Some(op)) => {
                    self.send(ui.ctx(), op.plan, Some(op.pending), op.timeout);
                    return true;
                }
                Err(e) => {
                    ui.colored_label(tone(ui, AMBER), e.to_string());
                }
                Ok(None) => {}
            }
            return false;
        }
        self.draft.fields(ui);
        ui.add_space(8.);
        let plan = match self.draft.plan(self.bcd) {
            Ok(p) => p,
            Err(e) => {
                ui.colored_label(tone(ui, AMBER), e.to_string());
                return false;
            }
        };
        ui.strong(if plan.apdu {
            "Preview · CCID"
        } else {
            "Preview · CTAPHID CBOR"
        });
        for frame in &plan.frames {
            if plan.public || self.draft.family == Family::Raw {
                ui.monospace(hex(frame));
            } else {
                ui.weak(format!("{} bytes · payload hidden", frame.len()));
            }
        }
        if plan.confirm {
            let mut identity = rsk_crypto::sha256(name.as_bytes());
            for data in &plan.frames {
                identity = rsk_crypto::sha256(
                    &[identity.as_slice(), rsk_crypto::sha256(data).as_slice()].concat(),
                );
            }
            let mut checked = self.confirmation.as_ref() == Some(&identity);
            if ui
                .checkbox(
                    &mut checked,
                    format!("Allow this operation on {name}. It may change or erase data."),
                )
                .changed()
            {
                self.confirmation = checked.then_some(identity);
            }
            if !checked {
                self.confirmation = None;
                return false;
            }
        }
        ui.add_space(8.);
        if send_button(ui, ready) {
            self.playground.registered = false;
            self.send(ui.ctx(), plan, None, Duration::from_secs(60));
            return true;
        }
        false
    }
    fn modal(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        status: &Value,
        name: &str,
    ) -> Option<View> {
        let mut next = None;
        let area = ctx.screen_rect();
        let popup = dialog(
            ctx,
            (
                "requests",
                path,
                self.draft.family as u8,
                self.pane == Pane::Result,
            ),
        )
        .show(ctx, |ui| {
            ui.set_width((area.width() - 70.).clamp(208., 630.));
            if self.pane == Pane::Edit && self.draft.family == Family::WebAuthn {
                ui.set_height((area.height() - 82.).clamp(212., 747.));
            }
            if modal_title(ui, "Requests") {
                self.pane = Pane::Closed;
            }
            let board = status["build"]["board"].as_str().unwrap_or("Virtual board");
            ui.strong(name);
            ui.weak(format!("{board} · {}", metadata::transport(status)));
            ui.add_space(10.);
            let height = (area.height() - 205.).clamp(125., 625.);
            let long = self.pane == Pane::Edit
                && matches!(self.draft.family, Family::WebAuthn | Family::Raw);
            egui::ScrollArea::vertical()
                .id_salt((self.draft.family as u8, self.pane == Pane::Result))
                .auto_shrink([false, !long])
                .max_height(height)
                .show(ui, |ui| match self.pane {
                    Pane::Edit => {
                        if self.edit(ui, path, status, name) {
                            next = Some(View::Focus)
                        }
                    }
                    Pane::Result => {
                        ui.strong(&self.summary);
                        ui.add(
                            egui::Label::new(egui::RichText::new(&self.detail).font(mono())).wrap(),
                        );
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if self.playground.registered && ui.button("Authenticate").clicked() {
                                match self.playground.login() {
                                    Ok(()) => self.pane = Pane::Edit,
                                    Err(e) => self.detail = e.to_string(),
                                }
                            }
                            if ui.button("Edit request").clicked() {
                                self.pane = Pane::Edit;
                            }
                            for (label, view) in
                                [("Workbench", View::Workbench), ("Timeline", View::Timeline)]
                            {
                                if ui.button(label).clicked() {
                                    next = Some(view);
                                    self.pane = Pane::Closed;
                                }
                            }
                        });
                    }
                    Pane::Closed => {}
                });
        });
        if popup.should_close() {
            self.pane = Pane::Closed;
            self.confirmation = None;
        }
        next
    }
}

impl Desktop {
    pub(super) fn requests_open(&self) -> bool {
        self.running().is_some_and(|d| d.client.open())
    }
    pub(super) fn requests_button(&mut self, ui: &mut Ui, r: Rect, compact: bool) {
        let Some(path) = self.running().map(|d| d.path.clone()) else {
            let mut empty = child(ui, "unavailable", r);
            empty.disable();
            shell::request_button(&mut empty, r, compact, false);
            return;
        };
        let Some(d) = self.devices.get_mut(&path) else {
            return;
        };
        if shell::request_button(ui, r, compact, d.client.visible()) {
            if d.client.flight.is_some() {
                d.client.cancel("Request cancelled");
            } else {
                d.client.pane = Pane::Edit;
                d.client.confirmation = None;
                d.contact = None;
                d.board.lock();
                self.page = Page::Key(path);
            }
        }
    }
    pub(super) fn request_frame(&mut self, ctx: &egui::Context) {
        let mut next = None;
        for (path, d) in &mut self.devices {
            let selected = matches!(&self.page,Page::Key(p) if p==path);
            if !selected && d.client.flight.is_some() {
                d.client.cancel("Cancelled when leaving the key");
            }
            d.client.poll(ctx, &d.status);
            if !selected {
                continue;
            }
            if let Some(f) = &d.client.flight {
                let label = f.plan.label;
                let top = if ctx.screen_rect().width() < COMPACT_WIDTH {
                    103.
                } else {
                    72.
                };
                egui::Area::new(egui::Id::new(("pending", path)))
                    .anchor(egui::Align2::CENTER_TOP, [0., top])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                ui.spinner();
                                if ui.button("Cancel").clicked() {
                                    d.client.cancel("Request cancelled")
                                }
                            });
                        });
                    });
            } else if d.client.open() {
                let name = d.name().to_owned();
                let cursor = d.inspector.cursor();
                next = d.client.modal(ctx, path, &d.status, &name);
                if d.client.flight.is_some() {
                    d.client.after = cursor;
                } else if matches!(next, Some(View::Workbench | View::Timeline)) {
                    d.inspector.exchange_after(d.client.after);
                }
            }
        }
        if let Some(view) = next {
            self.switch_view(view)
        }
    }
}
