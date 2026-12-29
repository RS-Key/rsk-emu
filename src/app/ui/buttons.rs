// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) enum Row {
    Gestures(u16),
    Prompt { touch: bool, deny: bool },
}

impl Row {
    pub fn prompt(d: &Device) -> Option<Self> {
        let touch = d.can_answer("touch");
        let deny = d.can_answer("deny");
        (touch || deny).then_some(Self::Prompt { touch, deny })
    }

    pub fn board(d: &Device, hold_ms: u16) -> Option<Self> {
        if d.state() == State::Waiting {
            Self::prompt(d)
        } else {
            (d.board.accepts_input() && session::enabled(&d.status, "button"))
                .then_some(Self::Gestures(hold_ms))
        }
    }

    pub fn show(self, ui: &mut Ui, d: &mut Device, r: Rect, shortcuts: bool) {
        let id = (std::mem::discriminant(&self), workspace::input_id(d));
        let mut actions = child(ui, id, r);
        let width = if r.height() > 40. { 76. } else { 64. };
        let secondary = tail(r, width);
        let main = cell(r, 0., r.width() - width - ui.spacing().item_spacing.x);
        match self {
            Self::Gestures(hold_ms) => {
                if !d.can("button") || d.status["waiting"] == true {
                    actions.disable();
                }
                if primary(&mut actions, main, "Click BOOT", false) {
                    d.send(
                        ui.ctx(),
                        "Sending gesture…",
                        json!({"action":"button","gesture":"click"}),
                    );
                }
                if alternative(&mut actions, secondary, "Hold", INK) {
                    d.send(
                        ui.ctx(),
                        "Sending gesture…",
                        json!({"action":"button","gesture":"hold","duration":hold_ms}),
                    );
                }
            }
            Self::Prompt { touch, deny } => {
                let button = d.status["panel"] == false;
                let name = if button { "Press BOOT" } else { "Confirm" };
                if touch
                    && primary(
                        &mut actions,
                        if deny { main } else { r },
                        name,
                        button && shortcuts,
                    )
                {
                    d.send(ui.ctx(), "Responding…", json!({"action":"touch"}));
                }
                if deny && alternative(&mut actions, secondary, "Deny", BAD) {
                    d.send(ui.ctx(), "Responding…", json!({"action":"deny"}));
                }
            }
        }
    }
}

fn primary(ui: &mut Ui, r: Rect, name: &str, shortcut: bool) -> bool {
    let res = click(ui, r, "primary", name);
    ui.painter().rect_filled(r, 8, tone(ui, PRIMARY));
    if res.has_focus() || res.hovered() {
        outline(ui, r, INK);
    }
    let big = r.height() > 40.;
    let padding = if big {
        16.
    } else {
        ui.spacing().button_padding.x
    };
    let content = inset(r, padding);
    let fs = if big { 15. } else { 13. };
    let gap = ui.spacing().item_spacing.x;
    icon(
        ui,
        content.left_center() + vec2(8., 0.),
        Icon::Pointer,
        ON_ACTION,
    );
    let text = rest(content, 16. + gap);
    let width = label(ui, text, name, strong(fs), ON_ACTION);
    if shortcut && text.width() >= width + 56. + gap {
        let kbd =
            tail(content, 56.).shrink2(vec2(0., (r.height() - ui.spacing().interact_size.y) / 2.));
        outline(ui, kbd, ON_ACTION);
        ui.painter().text(
            kbd.center(),
            egui::Align2::CENTER_CENTER,
            shortcuts::CONFIRM.hint(),
            mono(),
            tone(ui, ON_ACTION),
        );
    }
    res.clicked()
}

fn alternative(ui: &mut Ui, r: Rect, name: &str, color: egui::Color32) -> bool {
    let res = click(ui, r, "secondary", name);
    if res.hovered() || res.has_focus() {
        outline(ui, r, color);
    }
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        name,
        body(),
        tone(ui, color),
    );
    res.clicked()
}

#[cfg(all(test, unix))]
#[path = "buttons_tests.rs"]
mod tests;
