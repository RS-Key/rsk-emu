// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::{Context, ViewportCommand};

pub(super) struct Target {
    path: PathBuf,
    name: String,
    request: Value,
}

impl Target {
    fn temporary(d: &Device) -> Option<Self> {
        if !d.temporary() || !d.status["device_id"].is_null() {
            return None;
        }
        Some(Self {
            path: d.path.clone(),
            name: d.name().into(),
            request: session::command(&d.status, json!({"action":"stop"})),
        })
    }

    fn stop(self) -> Result<()> {
        ensure!(
            self.request["session"].is_string() && self.request["attachment"].is_u64(),
            "missing session or attachment"
        );
        let reply = ipc::request(&self.path, self.request)?;
        ensure!(reply["process"] == false, "owner did not confirm stop");
        wait_for_stop(&self.path)
    }
}

fn stop_all(keys: Vec<Target>) -> Result<()> {
    let mut failures = Vec::new();
    for key in keys {
        let name = key.name.clone();
        if let Err(e) = key.stop() {
            failures.push(format!("{name} · {e:#}"));
        }
    }
    ensure!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[derive(Default)]
pub(super) enum Exit {
    #[default]
    Idle,
    Checking,
    Confirm(Vec<Target>),
    Stopping(Job<()>),
    Failed(String),
    Approved,
}

enum Choice {
    Keep,
    Stop,
    Cancel,
}

impl Exit {
    pub fn active(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub fn request(&mut self, ctx: &Context, devices: &BTreeMap<PathBuf, Device>, scanning: bool) {
        let close = ctx.input(|i| i.viewport().close_requested());
        if matches!(self, Self::Approved) || !close && !matches!(self, Self::Checking) {
            return;
        }
        if matches!(self, Self::Idle | Self::Checking) {
            // Discovery can finish a frame before the first status for each owner.
            if scanning || devices.values().any(Device::connecting) {
                *self = Self::Checking;
            } else {
                let keys: Vec<_> = devices.values().filter_map(Target::temporary).collect();
                if keys.is_empty() {
                    if !close {
                        self.approve(ctx);
                    }
                    return;
                }
                *self = Self::Confirm(keys);
            }
        }
        if close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            }
        }
    }

    fn approve(&mut self, ctx: &Context) {
        *self = Self::Approved;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    pub fn show(&mut self, ctx: &Context) {
        if let Self::Stopping(job) = self
            && let Some(result) = job.poll()
        {
            match result {
                Ok(()) => self.approve(ctx),
                Err(e) => *self = Self::Failed(e.to_string()),
            }
        }
        if matches!(self, Self::Idle | Self::Approved) {
            return;
        }
        let size = ctx.screen_rect().size();
        let compact = size.x < 550.;
        let mut frame = dialog_frame(ctx);
        if compact {
            frame.inner_margin = egui::Margin::same(12);
        }
        let modal = dialog(ctx, "exit-temporary").frame(frame).show(ctx, |ui| {
            ui.set_width(if compact {
                (size.x - 44.).min(320.)
            } else {
                464.
            });
            ui.spacing_mut().item_spacing.y = 6.;
            match self {
                Self::Confirm(keys) => confirmation(ui, keys, compact, size.y),
                Self::Failed(message) => {
                    ui.strong("Could not stop every key");
                    egui::ScrollArea::vertical()
                        .max_height((size.y - 150.).min(230.))
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(message.as_str()).wrap());
                        });
                    let r = band(ui, 34.);
                    button(ui, r, "Back to emulator", Icon::None)
                        .clicked()
                        .then_some(Choice::Cancel)
                }
                Self::Checking | Self::Stopping(_) => {
                    let checking = matches!(self, Self::Checking);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if checking {
                            "Checking keys…"
                        } else {
                            "Stopping keys…"
                        });
                    });
                    if checking {
                        let keep = band(ui, 34.);
                        let cancel = band(ui, 32.);
                        if control(ui, keep, "Keep in background", Icon::None, PRIMARY).clicked() {
                            return Some(Choice::Keep);
                        }
                        return button(ui, cancel, "Cancel", Icon::None)
                            .clicked()
                            .then_some(Choice::Cancel);
                    }
                    None
                }
                _ => None,
            }
        });
        if matches!(self, Self::Stopping(_)) {
            return;
        }
        match modal.inner {
            Some(Choice::Keep) => self.approve(ctx),
            Some(Choice::Stop) => {
                if let Self::Confirm(keys) = self {
                    let keys = std::mem::take(keys);
                    *self = Self::Stopping(Job::spawn(ctx, move || stop_all(keys)));
                }
            }
            Some(Choice::Cancel) => *self = Self::Idle,
            None if modal.should_close() => *self = Self::Idle,
            None => return,
        }
        ctx.request_repaint();
    }
}

fn confirmation(ui: &mut Ui, keys: &[Target], compact: bool, height: f32) -> Option<Choice> {
    let single = keys.len() == 1;
    let title = if single {
        "Temporary key".into()
    } else {
        format!("{} temporary keys", keys.len())
    };
    let head = band(ui, 26.);
    label(
        ui,
        head,
        title,
        strong(if compact { 16. } else { 20. }),
        INK,
    );
    egui::ScrollArea::vertical()
        .max_height((height - 224.).clamp(28., 160.))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            for key in keys {
                let r = band(ui, 28.);
                ui.painter().rect_filled(r, 6, tone(ui, ALERT));
                icon(ui, r.left_center() + vec2(16., 0.), Icon::Clock, AMBER);
                label(ui, rest(r, 32.), &key.name, strong(13.), AMBER);
                ui.interact(r, ui.id().with(&key.path), egui::Sense::hover())
                    .on_hover_text(&key.name);
            }
        });
    ui.label(if single {
        "Stopping this key deletes its credentials."
    } else {
        "Stopping these keys deletes their credentials."
    });
    if !compact {
        ui.add_space(10.);
    }
    let bar = band(ui, 34.);
    let keep = if compact { bar } else { cell(bar, 100., 182.) };
    if control(ui, keep, "Keep in background", Icon::None, PRIMARY).clicked() {
        return Some(Choice::Keep);
    }
    let stop = if compact {
        band(ui, 34.)
    } else {
        tail(bar, 172.)
    };
    let action = if single {
        "Stop and delete"
    } else {
        "Stop and delete all"
    };
    if control(ui, stop, action, Icon::None, BAD).clicked() {
        return Some(Choice::Stop);
    }
    let cancel = if compact {
        band(ui, 32.)
    } else {
        cell(bar, 0., 90.)
    };
    button(ui, cancel, "Cancel", Icon::None)
        .clicked()
        .then_some(Choice::Cancel)
}

#[cfg(test)]
#[path = "closing_tests.rs"]
mod tests;
