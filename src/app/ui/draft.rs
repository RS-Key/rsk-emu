// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) fn cards(
    ui: &mut Ui,
    small_window: bool,
    fixed: bool,
    unknown: bool,
    lcd: bool,
    selected: bool,
) -> Option<board::Kind> {
    let mut chosen = None;
    let board = band(ui, if small_window { 24. } else { 37. });
    label(ui, board, "Board", body(), INK);

    let cards = band(ui, if small_window { 84. } else { 134. });
    let w = (cards.width() - 16.) / 3.;
    for (i, (kind, name, hint)) in board::CHOICES.into_iter().enumerate() {
        let display = kind == board::Kind::Display;
        let pico = kind == board::Kind::Pico;
        let a = cell(cards, i as f32 * (w + 8.), w);
        let active = !unknown && display == lcd && (display || pico == selected);
        let allowed = !fixed || (!unknown && !lcd && !display);
        let mut action = child(ui, name, a);
        if !allowed {
            action.disable();
        }
        let res = click(&mut action, a, name, name);
        ui.painter().rect_filled(
            a,
            8,
            tone(
                ui,
                if active {
                    PICK
                } else if res.hovered() {
                    HEAD
                } else {
                    BG
                },
            ),
        );
        outline(
            ui,
            a,
            if active || res.has_focus() {
                BLUE
            } else {
                LINE
            },
        );
        let dot = a.min + vec2(15., 15.);
        ui.painter().circle_stroke(
            dot,
            5.,
            egui::Stroke::new(1_f32, tone(ui, if active { BLUE } else { MUTED })),
        );
        if active {
            ui.painter().circle_filled(dot, 3., tone(ui, BLUE));
        }
        if small_window {
            board::miniature(
                ui,
                cell(a, 23., 32.).shrink2(vec2(0., 10.)),
                display,
                pico,
                None,
            );
            label(
                ui,
                rest(row(a, 18., 24.), 60.),
                name,
                egui::FontId::proportional(11.5),
                INK,
            );
            label(
                ui,
                rest(row(a, 43., 21.), 60.),
                hint,
                egui::FontId::proportional(11.),
                SUB,
            );
        } else {
            board::miniature(ui, inset(row(a, 10., 68.), 22.), display, pico, None);
            for (text, y, color) in [(name, 94., INK), (hint, 116., SUB)] {
                ui.painter().text(
                    a.center_top() + vec2(0., y),
                    egui::Align2::CENTER_CENTER,
                    text,
                    egui::FontId::proportional(if y < 100. { 13. } else { 12. }),
                    tone(ui, color),
                );
            }
        }
        if res.clicked() {
            chosen = Some(kind);
        }
    }
    ui.add_space(9.);
    if fixed {
        ui.weak("The profile or snapshot determines the board.");
    } else if selected && !lcd {
        #[cfg(not(target_arch = "wasm32"))]
        ui.weak("Token2 Pico changes the model only. It uses the button firmware.");
        #[cfg(target_arch = "wasm32")]
        ui.weak("Uses the standard button firmware if the release has no Token2 image.");
    }
    chosen
}
pub(super) struct Layout {
    pub page: Ui,
    pub r: Rect,
    pub area: Rect,
    pub picture: Rect,
    pub width: f32,
    pub foot: f32,
    pub close: bool,
    pub short: bool,
}
pub(super) fn layout(ui: &mut Ui, r: Rect, busy: bool) -> Layout {
    let narrow = cfg!(target_arch = "wasm32") && r.width() < 760.;
    let size = if narrow {
        vec2((r.width() - 16.).min(540.), (r.height() - 16.).min(540.))
    } else {
        vec2((r.width() - 40.).min(950.), (r.height() - 26.).min(676.))
    };
    let center = egui::pos2(
        r.center().x,
        if narrow {
            r.top() + 8. + size.y / 2.
        } else {
            ui.ctx().screen_rect().center().y.max(r.top() + size.y / 2.)
        },
    );
    let r = Rect::from_center_size(center, size);
    ui.painter().rect_filled(r, 16, tone(ui, BG));
    ui.painter().rect_stroke(
        r,
        16,
        egui::Stroke::new(1_f32, tone(ui, BORDER)),
        egui::StrokeKind::Inside,
    );
    let r = r.shrink(1.);
    let mut page = child(ui, "draft", r);
    if busy {
        page.disable();
    }
    let short = r.height() < 640.;
    let top = row(r, 0., if short { 52. } else { 69. });
    label(&page, inset(top, 25.), "New virtual key", strong(20.), INK);
    let close = tool(
        &mut page,
        tail(inset(top, 16.), 34.).shrink2(vec2(0., 16.)),
        "Close",
        Icon::Close,
    )
    .clicked();
    line(&page, top);
    let foot = if short { 54. } else { 66. };
    let area = row(r, top.height(), r.height() - top.height() - foot);
    let width = if narrow {
        0.
    } else {
        (area.width() * 0.42).min(area.width() - 518.)
    };
    let picture = cell(area, 0., width);
    Layout {
        page,
        r,
        area,
        picture,
        width,
        foot,
        close,
        short,
    }
}

pub(super) struct Actions {
    pub cancel: bool,
    pub create: bool,
    pub launch: bool,
    pub summary: Rect,
}
pub(super) fn actions(page: &mut Ui, bar: Rect, foot: f32, save: bool, disabled: bool) -> Actions {
    let compact = save && bar.width() < 316. && cfg!(target_arch = "wasm32");
    let width = if compact {
        232.
    } else if save {
        316.
    } else {
        188.
    };
    let actions = tail(row(bar, (foot - 35.) / 2., 35.), width);
    let cancel = control(page, cell(actions, 0., 72.), "Cancel", Icon::None, RAISED).clicked();
    let mut start_ui = child(page, "start", rest(actions, 80.));
    if disabled {
        start_ui.disable();
    }
    let create = save
        && !compact
        && button(&mut start_ui, cell(actions, 80., 76.), "Create", Icon::None).clicked();
    let launch = control(
        &mut start_ui,
        tail(actions, if save { 152. } else { 108. }),
        if save {
            "Create and start"
        } else {
            "Start key"
        },
        Icon::Add,
        PRIMARY,
    )
    .clicked();
    Actions {
        cancel,
        create,
        launch,
        summary: cell(bar, 0., bar.width() - width - 12.),
    }
}
