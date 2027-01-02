// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! The built-in client only talks to its selected virtual bus.
use super::*;
use std::collections::VecDeque;
mod commands;
mod layout;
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

    fn preview(&mut self, ui: &mut Ui, name: &str) -> Result<Option<Plan>> {
        self.draft.fields(ui);
        ui.add_space(8.);
        let plan = self.draft.plan(self.bcd)?;
        layout::section(
            ui,
            if plan.apdu {
                "Preview · CCID"
            } else {
                "Preview · CTAPHID CBOR"
            },
            if plan.apdu { Icon::Card } else { Icon::Usb },
        );
        for frame in &plan.frames {
            if plan.public || self.draft.family == Family::Raw {
                ui.add(egui::Label::new(egui::RichText::new(hex(frame)).font(mono())).wrap());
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
                return Ok(None);
            }
        }
        Ok(Some(plan))
    }

    fn edit(
        &mut self,
        ui: &mut Ui,
        path: &Path,
        status: &Value,
        name: &str,
        _identity: Rect,
    ) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let ready = self.port.connected();
        #[cfg(target_arch = "wasm32")]
        let ready = {
            let _ = path;
            status["ready"] == true
        };
        #[cfg(not(target_arch = "wasm32"))]
        let ready = if !ready {
            if status["host"] == true {
                ui.label("The system owns this key. Create a key with Export only (USB/IP) to use Requests.");
            } else if self.port.opening() {
                ui.spinner();
                ui.label("Connecting to this virtual key…");
            } else {
                let r = band(ui, 34.);
                if button(ui, cell(r, 0., 192.), "Connect to virtual USB", Icon::Link).clicked() {
                    self.summary.clear();
                    if let Err(e) = self.port.open(ui.ctx(), path, status) {
                        self.summary = e.to_string();
                    }
                }
            }
            false
        } else if link(ui, tail(_identity, 142.), "Release virtual USB") {
            self.port = Transport::default();
            self.bcd = None;
            false
        } else {
            true
        };
        if !ready && !self.summary.is_empty() {
            ui.colored_label(tone(ui, AMBER), &self.summary);
        }
        let mut selected = self.draft.family;
        layout::families(ui, &mut selected);
        if selected != self.draft.family {
            self.draft.family(selected);
            self.confirmation = None;
        }
        let height = (ui.ctx().screen_rect().height() - 296.).clamp(64., 562.);
        if selected == Family::WebAuthn {
            match self.playground.edit(ui, ready, name, height) {
                Ok(Some(op)) => {
                    self.send(ui.ctx(), op.plan, Some(op.pending), op.timeout);
                    return true;
                }
                Err(e) => self.finish("Request failed".into(), e.to_string()),
                Ok(None) => {}
            }
        } else if let Some(plan) = layout::editor(ui, height, ready, selected as u8, |ui| {
            self.preview(ui, name)
        }) {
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
        let popup = dialog(ctx, ("requests", path, self.pane == Pane::Result)).show(ctx, |ui| {
            ui.set_width((area.width() - 72.).clamp(208., 632.));
            if modal_title(ui, "Requests") {
                self.pane = Pane::Closed;
            }
            let board = status["build"]["board"].as_str().unwrap_or("Virtual board");
            let bus = metadata::transport(status);
            let narrow = ui.available_width() < 500.;
            let identity = band(ui, if narrow { 44. } else { 28. });
            let limit = identity.width();
            #[cfg(not(target_arch = "wasm32"))]
            let limit = if self.port.connected() && self.pane == Pane::Edit {
                limit - 150.
            } else {
                limit
            };
            let first = row(identity, 0., if narrow { 20. } else { identity.height() });
            icon(ui, first.left_center() + vec2(8., 0.), Icon::Board, BLUE);
            let w = label(
                ui,
                cell(first, 24., (limit - 24.).min(156.)),
                name,
                strong(14.),
                INK,
            );
            let info = if narrow {
                footer(identity, 20.)
            } else {
                cell(first, w + 36., limit - w - 36.)
            };
            label(ui, info, format!("{board}  ·  {bus}"), small(), SUB);
            match self.pane {
                Pane::Edit => {
                    if self.edit(ui, path, status, name, identity) {
                        next = Some(View::Focus);
                    }
                }
                Pane::Result => next = self.result(ui, area.height()),
                Pane::Closed => {}
            }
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
            shell::request_button(&mut empty, r, compact, None);
            return;
        };
        let Some(d) = self.devices.get_mut(&path) else {
            return;
        };
        if shell::request_button(ui, r, compact, Some(&d.client)) {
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
            if d.client.open() {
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

#[cfg(test)]
#[path = "composer/tests.rs"]
mod tests;
