// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Shared controls for the request editor on desktop and in the browser.
use super::*;

const CONTROL: f32 = 36.;
const GUTTER: f32 = 16.;
const PAIR: f32 = 484.;

pub(super) fn families(ui: &mut Ui, current: &mut Family) {
    let choices = [
        Family::Ctap,
        Family::WebAuthn,
        Family::OpenPgp,
        Family::Piv,
        Family::Oath,
        Family::Raw,
    ];
    if ui.available_width() >= 404. {
        let strip = band(ui, 42.);
        tabs(ui, strip, current, &choices.map(|f| (f, f.label())));
    } else {
        let r = band(ui, CONTROL);
        dropdown(ui, r, "protocol", current.label(), |ui| {
            for f in choices {
                ui.selectable_value(current, f, f.label());
            }
        });
    }
}

pub(super) fn caption(ui: &mut Ui, name: &str) {
    let r = band(ui, 16.);
    label(ui, r, name, small(), SUB);
}

pub(super) fn select(ui: &mut Ui, name: &str, value: &str, options: impl FnOnce(&mut Ui)) {
    caption(ui, name);
    let r = band(ui, CONTROL);
    dropdown(ui, r, name, value, options);
}

pub(super) fn text(ui: &mut Ui, name: &str, value: &mut String, code: bool) {
    caption(ui, name);
    let r = band(ui, CONTROL);
    edit(ui, r, value, code);
}

fn edit(ui: &mut Ui, r: Rect, value: &mut String, code: bool) {
    let response = ui.place(
        r,
        egui::TextEdit::singleline(value)
            .font(if code { mono() } else { body() })
            .char_limit(4096)
            .min_size(r.size())
            .desired_width((r.width() - 20.).max(1.))
            .margin(egui::Margin::symmetric(10, 8)),
    );
    if response.has_focus() {
        outline(ui, r.expand(1.), BLUE);
    }
}

pub(super) fn generated(ui: &mut Ui, name: &str, value: &mut String, action: &str) -> bool {
    caption(ui, name);
    let r = band(ui, CONTROL);
    edit(ui, cell(r, 0., r.width() - 44.), value, true);
    tool(ui, tail(r, CONTROL), action, Icon::Refresh).clicked()
}

pub(super) fn pair(ui: &mut Ui, id: &str, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let wide = ui.available_width() >= PAIR;
    let r = band(ui, if wide { 60. } else { 132. });
    let w = (r.width() - GUTTER) * 0.5;
    let (a, b) = if wide {
        (cell(r, 0., w), tail(r, w))
    } else {
        (row(r, 0., 60.), footer(r, 60.))
    };
    let mut draw = |side: bool, area| {
        let mut slot = child(ui, (id, side), area);
        slot.set_clip_rect(area.expand(3.).intersect(ui.clip_rect()));
        slot.spacing_mut().item_spacing.y = 8.;
        slot
    };
    left(&mut draw(false, a));
    right(&mut draw(true, b));
}

pub(super) fn section(ui: &mut Ui, name: &str, glyph: Icon) {
    ui.add_space(12.);
    let r = band(ui, 24.);
    icon(ui, r.left_center() + vec2(8., 0.), glyph, BLUE);
    let width = label(ui, rest(r, 24.), name, strong(14.), INK);
    if width + 40. < r.width() {
        line(ui, rest(row(r, 0., 13.), width + 36.));
    }
}

pub(super) fn editor<T>(
    ui: &mut Ui,
    height: f32,
    ready: bool,
    page: impl std::hash::Hash,
    content: impl FnOnce(&mut Ui) -> Result<Option<T>>,
) -> Option<T> {
    let draft = egui::ScrollArea::vertical()
        .id_salt(("request fields", page))
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.add_space(8.);
            let value = content(ui);
            ui.add_space(8.);
            value
        })
        .inner;
    let draft = match draft {
        Ok(value) => value,
        Err(e) => {
            ui.colored_label(tone(ui, AMBER), format!("Check request · {e}"));
            None
        }
    };
    let rule = band(ui, 1.);
    line(ui, rule);
    ui.add_space(4.);
    let row = band(ui, CONTROL);
    let send = tail(row, 104.);
    if button(ui, cell(row, row.width() - 190., 78.), "Cancel", Icon::None).clicked() {
        ui.close();
    }
    let mut action = child(ui, "submit", send);
    if !ready || draft.is_none() {
        action.disable();
        action.set_opacity(0.5);
    }
    if control(&mut action, send, "Send", Icon::Arrow, PRIMARY).clicked() && ready {
        draft
    } else {
        None
    }
}

impl Client {
    pub(super) fn result(&mut self, ui: &mut Ui, height: f32) -> Option<View> {
        let compact = ui.available_width() < 524.;
        let small = ui.available_width() < 368.;
        egui::ScrollArea::vertical()
            .id_salt(("reply", self.next))
            .max_height((height - if small { 294. } else { 232. }).clamp(72., 450.))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add_space(4.);
                ui.label(egui::RichText::new(&self.summary).font(strong(16.)));
                if !self.detail.is_empty() {
                    egui::Frame::new()
                        .inner_margin(12)
                        .corner_radius(8)
                        .fill(tone(ui, FIELD))
                        .stroke(egui::Stroke::new(1_f32, tone(ui, LINE)))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.add(
                                egui::Label::new(egui::RichText::new(&self.detail).font(mono()))
                                    .wrap(),
                            );
                        });
                }
                ui.add_space(4.);
            });
        let divider = band(ui, 1.);
        line(ui, divider);
        ui.add_space(4.);
        let r = band(ui, CONTROL);
        let mut x = 0.;
        for (name, glyph, view) in [
            ("Workbench", Icon::Workbench, View::Workbench),
            ("Timeline", Icon::Timeline, View::Timeline),
        ] {
            let w = if compact && !small { 36. } else { 112. };
            let slot = cell(r, x, w);
            let res = if compact && !small {
                tool(ui, slot, name, glyph)
            } else {
                control(ui, slot, name, glyph, egui::Color32::TRANSPARENT)
            };
            if res.clicked() {
                self.pane = Pane::Closed;
                return Some(view);
            }
            x += w + 4.;
        }
        let actions = if small { band(ui, CONTROL) } else { r };
        let edit = if self.playground.registered {
            let w = if small {
                (actions.width() - 8.) * 0.52
            } else {
                140.
            };
            if control(ui, tail(actions, w), "Authenticate", Icon::None, PRIMARY).clicked() {
                match self.playground.login() {
                    Ok(()) => self.pane = Pane::Edit,
                    Err(e) => self.detail = e.to_string(),
                }
            }
            let w2 = 110_f32.min(actions.width() - w - 8.);
            cell(actions, actions.width() - w - 8. - w2, w2)
        } else {
            tail(actions, 110.)
        };
        if button(ui, edit, "Edit request", Icon::None).clicked() {
            self.pane = Pane::Edit;
        }
        None
    }
}
