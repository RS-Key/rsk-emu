// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use board::Kind;

impl Desktop {
    pub(in super::super) fn empty_focus(&mut self, ui: &mut Ui, r: Rect) {
        let saved = !self.saved_keys().is_empty();
        let height = if saved { 408. } else { 354. };
        let stacked = cfg!(target_arch = "wasm32") && r.width() < 760.;
        let (stage, side) = if stacked {
            let split = (r.height() - height - 38.).max(120.);
            (row(r, 0., split), inset(below(r, split + 14.), 20.))
        } else {
            layout(r)
        };
        let selected = self.preview.unwrap_or(if self.prefs.pico {
            Kind::Pico
        } else {
            Kind::One
        });
        board::dots(ui, stage, self.prefs.grid);
        vertical(ui, stage);
        let display = selected == Kind::Display;
        let pico = selected == Kind::Pico;
        let preview_height = (stage.height() * 0.68).min(580.);
        let area =
            Rect::from_center_size(stage.center(), vec2(stage.width() - 96., preview_height));
        board::miniature(ui, area, display, pico, None);
        let caption = |y, text: &str| {
            ui.painter().text(
                egui::pos2(stage.center().x, y),
                egui::Align2::CENTER_CENTER,
                text,
                mono(),
                tone(ui, SUB),
            );
        };
        let offset = if stacked {
            (stage.height() * 0.08).min(38.)
        } else {
            38.
        };
        caption(stage.top() + offset, "Board preview");
        caption(stage.bottom() - offset, board::face(display, pico).1);
        let y = if stacked {
            0.
        } else {
            r.center().y - side.top() - height * 0.5
        };
        let panel = row(side, y, height);
        label(ui, row(panel, 0., 48.), "No active key", strong(32.), INK);
        label(
            ui,
            row(panel, 50., 26.),
            "Choose a board for a new virtual key.",
            body(),
            SUB,
        );
        for (i, (kind, name, hint)) in board::CHOICES.into_iter().enumerate() {
            let item = row(panel, 98. + i as f32 * 67., 59.);
            let pick = click(ui, item, ("board choice", i), name);
            let active = kind == selected;
            let bg = if active {
                PICK
            } else if pick.hovered() {
                RAISED
            } else {
                SIDE
            };
            ui.painter().rect_filled(item, 7, tone(ui, bg));
            outline(
                ui,
                item,
                if active || pick.has_focus() {
                    BLUE
                } else {
                    LINE
                },
            );
            let art = cell(item, 12., 36.).shrink2(vec2(0., 8.));
            board::miniature(ui, art, kind == Kind::Display, kind == Kind::Pico, None);
            label(ui, rest(row(item, 7., 23.), 62.), name, strong(15.), INK);
            label(ui, rest(row(item, 29., 22.), 62.), hint, small(), SUB);
            if active {
                icon(ui, item.right_center() - vec2(23., 0.), Icon::Check, BLUE);
            }
            if pick.clicked() {
                self.preview = Some(kind);
            }
        }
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
                #[cfg(not(target_arch = "wasm32"))]
                self.library.browse(library::Kind::Device);
            }
            self.page = Page::Library;
        }
    }
}
