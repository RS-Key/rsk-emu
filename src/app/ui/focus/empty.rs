// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use board::Kind;

impl Desktop {
    pub(in super::super) fn empty_focus(&mut self, ui: &mut Ui, r: Rect) {
        let (stage, side) = layout(r);
        let saved = !self.saved_keys().is_empty();
        let height = if saved { 408. } else { 354. };
        let panel = row(side, r.center().y - side.top() - height * 0.5, height);
        label(ui, row(panel, 0., 48.), "No active key", strong(32.), INK);
        label(
            ui,
            row(panel, 50., 26.),
            "Choose a board for a new virtual key.",
            body(),
            SUB,
        );
        board::dots(ui, stage, self.prefs.grid);
        vertical(ui, stage);
        let selected = self.board_choices(ui, panel, stage);
        let caption = |y, text: &str| {
            ui.painter().text(
                egui::pos2(stage.center().x, y),
                egui::Align2::CENTER_CENTER,
                text,
                mono(),
                tone(ui, SUB),
            );
        };
        caption(stage.top() + 38., board::PREVIEW_HINT);
        let (_, name) = board::face(selected == Kind::Display, selected == Kind::Pico);
        caption(stage.bottom() - 38., name);
        if control(
            ui,
            row(panel, 312., 42.),
            "New virtual key",
            Icon::Add,
            PRIMARY,
        )
        .clicked()
        {
            self.draft = form::Draft::for_board(self.prefs, selected);
            self.page = Page::New;
        }
        if saved && button(ui, row(panel, 366., 42.), "Key library", Icon::Folder).clicked() {
            if let Some(id) = self.library.selected_device().map(str::to_owned) {
                self.library.focus(id);
            } else {
                self.library.browse(library::Kind::Device);
            }
            self.page = Page::Library;
        }
    }

    fn board_choices(&mut self, ui: &mut Ui, panel: Rect, stage: Rect) -> Kind {
        let mut selected = self.preview.unwrap_or(if self.prefs.pico {
            Kind::Pico
        } else {
            Kind::One
        });
        let item = |i: usize| row(panel, 98. + i as f32 * 67., 59.);
        let mut target = egui::Vec2::ZERO;
        for (i, (kind, name, _)) in board::CHOICES.into_iter().enumerate() {
            let r = item(i);
            let pick = click(ui, r, ("board choice", i), name);
            if pick.clicked() {
                selected = kind;
                self.preview = Some(kind);
            }
            if kind == selected {
                target = r.min - panel.min;
            }
            let bg = if pick.hovered() { RAISED } else { SIDE };
            ui.painter().rect_filled(r, 7, tone(ui, bg));
            outline(ui, r, if pick.has_focus() { BLUE } else { LINE });
        }

        let offset = motion::slide(ui, ui.id().with("board selection"), target);
        let highlight = Rect::from_min_size(panel.min + offset, item(0).size());
        ui.painter().rect_filled(highlight, 7, tone(ui, PICK));
        icon(
            ui,
            highlight.right_center() - vec2(23., 0.),
            Icon::Check,
            BLUE,
        );

        for (i, (kind, name, hint)) in board::CHOICES.into_iter().enumerate() {
            let item = item(i);
            let active = kind == selected;
            let t = motion(ui, ui.id().with(("board preview", i)), active);
            // Keep the outline on the card so it never crosses the labels.
            if t > 0. {
                outline(ui, item, tone(ui, BLUE).gamma_multiply(t));
            }
            let art = cell(item, 12., 36.).shrink2(vec2(0., 8.));
            let lcd = kind == Kind::Display;
            let pico = kind == Kind::Pico;
            board::miniature(ui, art, lcd, pico, None);
            label(ui, rest(row(item, 7., 23.), 62.), name, strong(15.), INK);
            label(ui, rest(row(item, 29., 22.), 62.), hint, small(), SUB);

            if active {
                let mut preview = child(ui, "board preview", stage);
                preview.multiply_opacity(egui::lerp(0.55..=1., t));
                let height = (stage.height() * 0.68).min(580.);
                let area =
                    Rect::from_center_size(stage.center(), vec2(stage.width() - 96., height));
                let bounds = area.shrink2(area.size() * (0.02 * (1. - t)));
                self.board_preview.show(&mut preview, bounds, kind);
            }
        }
        selected
    }
}

#[cfg(test)]
#[path = "empty_tests.rs"]
mod tests;
