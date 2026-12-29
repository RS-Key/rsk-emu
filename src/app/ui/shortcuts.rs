// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::Key;

#[derive(Clone, Copy)]
pub(super) struct Binding {
    pub key: Key,
    pub name: &'static str,
}

impl Binding {
    const fn new(key: Key, name: &'static str) -> Self {
        Self { key, name }
    }

    pub fn tapped(self, ctx: &egui::Context) -> bool {
        ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e,
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                    if *key == self.key && modifiers.is_none()
                )
            })
        })
    }

    pub fn hint(self) -> &'static str {
        self.key.symbol_or_name()
    }
}

pub(super) const VIEWS: [(View, Binding, Icon, f32); 3] = [
    (
        View::Focus,
        Binding::new(Key::Num1, "Focus"),
        Icon::Focus,
        94.,
    ),
    (
        View::Workbench,
        Binding::new(Key::Num2, "Workbench"),
        Icon::Workbench,
        126.,
    ),
    (
        View::Timeline,
        Binding::new(Key::Num3, "Timeline"),
        Icon::Timeline,
        112.,
    ),
];
pub(super) const CONFIRM: Binding = Binding::new(Key::Space, "Confirm with BOOT");
pub(super) const ROTATE: Binding = Binding::new(Key::R, "Lock or unlock rotation");
pub(super) const BOARD_ONLY: Binding = Binding::new(Key::B, "Toggle Board only");
pub(super) const LOCK: Binding = Binding::new(Key::Escape, "Exit section, rotation or Board only");
pub(super) const NEW: Binding = Binding::new(Key::N, "New key");
pub(super) const PROFILES: Binding = Binding::new(Key::P, "Profiles");
pub(super) const SETTINGS: Binding = Binding::new(Key::Comma, "Settings");
pub(super) const THEME: Binding = Binding::new(Key::T, "Switch theme");
pub(super) const HELP: Binding = Binding::new(Key::F1, "Keyboard shortcuts");

fn group(ui: &mut Ui, title: &str, bindings: impl IntoIterator<Item = Binding>) {
    ui.add_space(ui.spacing().item_spacing.y);
    ui.label(
        egui::RichText::new(title)
            .font(strong(16.))
            .color(tone(ui, INK)),
    );
    const CAP: f32 = 72.;
    let h = ui.spacing().interact_size.y;
    for binding in bindings {
        let name = ui.painter().layout(
            binding.name.into(),
            body(),
            tone(ui, INK),
            ui.available_width() - CAP - ui.spacing().item_spacing.x,
        );
        let r = band(ui, name.size().y.max(h));
        ui.painter().galley(
            r.left_center() - vec2(0., name.size().y * 0.5),
            name,
            tone(ui, INK),
        );
        let cap = Rect::from_center_size(r.right_center() - vec2(CAP / 2., 0.), vec2(CAP, h));
        ui.painter().rect_filled(cap, 7, tone(ui, RAISED));
        outline(ui, cap, BORDER);
        ui.painter().text(
            cap.center(),
            egui::Align2::CENTER_CENTER,
            binding.hint(),
            mono(),
            tone(ui, INK),
        );
    }
}

#[derive(Default)]
pub(super) enum Help {
    #[default]
    Closed,
    Open,
    RestoreFocus,
}
impl Help {
    pub fn active(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    pub fn show(&mut self, res: egui::Response, enabled: bool, open: bool) {
        match self {
            Self::RestoreFocus => {
                res.request_focus();
                *self = Self::Closed;
                return;
            }
            Self::Closed if !open && !res.clicked() => return,
            _ => *self = Self::Open,
        }
        let frame = dialog_frame(&res.ctx);
        let modal = dialog(&res.ctx, "keyboard-shortcuts").show(&res.ctx, |ui| {
            let gap = ui.spacing().item_spacing.y;
            let size =
                ui.ctx().screen_rect().size() - frame.total_margin().sum() - vec2(gap, gap) * 2.;
            ui.set_width(size.x.clamp(240., 360.));
            ui.set_max_height(size.y.max(136.));
            if modal_title(ui, HELP.name) {
                ui.close();
            }
            let height = ui.available_height().max(64.);
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| {
                    for (key, direction) in [(Key::PageDown, -1.), (Key::PageUp, 1.)] {
                        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                            ui.scroll_with_delta(vec2(0., direction * height * 0.8));
                        }
                    }
                    if !enabled {
                        ui.label(
                            egui::RichText::new("Shortcuts are off in Settings.")
                                .color(tone(ui, AMBER)),
                        );
                    }
                    group(ui, "Navigation", VIEWS.map(|(_, binding, _, _)| binding));
                    let rule = band(ui, 1.);
                    line(ui, rule);
                    group(ui, "Device", [CONFIRM, ROTATE, BOARD_ONLY, LOCK]);
                    let rule = band(ui, 1.);
                    line(ui, rule);
                    group(ui, "Application", [NEW, PROFILES, SETTINGS, THEME, HELP]);
                    let rule = band(ui, 1.);
                    line(ui, rule);
                    ui.label(
                        egui::RichText::new("Closing the window leaves keys running.")
                            .font(small())
                            .color(tone(ui, SUB)),
                    );
                });
        });
        if modal.should_close() {
            // egui retires the modal's input layer at the end of the pass.
            *self = Self::RestoreFocus;
            res.ctx
                .request_discard("return keyboard control to Shortcuts");
        }
    }
}
