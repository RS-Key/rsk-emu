// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

impl Desktop {
    pub(in super::super) fn mobile(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let head = inset(row(r, 8., 40.), 12.);
        let running = self.running().is_some();
        let library = matches!(self.page, Page::Library);
        let home = (head.width() - 198.).min(104.);
        let first = cell(head, 0., home);
        if matches!(self.page, Page::Key(_)) {
            if button(ui, first, self.demo_label(), Icon::Test).clicked() {
                self.demo();
            }
        } else if button(ui, first, "RS-Key", Icon::Mark).clicked() {
            self.switch_view(View::Focus);
        }
        if !self.saved_keys().is_empty()
            && tool(ui, cell(head, home + 4., 40.), "Library", Icon::Folder).clicked()
        {
            self.page = Page::Library;
        }
        if tool(ui, cell(tail(head, 150.), 0., 40.), "Settings", Icon::Gear).clicked() {
            self.settings = Some(self.prefs);
        }
        if button(ui, tail(head, 104.), "New key", Icon::Add).clicked() {
            if let Some(kind) = self.preview.filter(|_| matches!(self.page, Page::Focus)) {
                self.draft = form::Draft::for_board(self.prefs, kind);
            }
            self.page = Page::New;
        }
        let mut main = below(r, 56.);
        if running && !matches!(self.page, Page::New) {
            let strip = inset(row(main, 0., 38.), 6.);
            let width = strip.width() / 3.;
            for (i, (view, title, glyph)) in [
                (View::Focus, "Focus", Icon::Focus),
                (View::Workbench, "Workbench", Icon::Workbench),
                (View::Timeline, "Timeline", Icon::Timeline),
            ]
            .into_iter()
            .enumerate()
            {
                if shell::action(
                    ui,
                    cell(strip, width * i as f32, width),
                    title,
                    glyph,
                    !library && self.prefs.view == view,
                ) {
                    self.switch_view(view);
                }
            }
            main = below(main, 46.);
        }
        if !self.notice.is_empty() {
            warning(ui, row(main, 0., 34.), &self.notice);
            if tool(ui, tail(row(main, 0., 34.), 36.), "Dismiss", Icon::Close).clicked() {
                self.notice.clear();
            }
            main = below(main, 34.);
        }
        line(ui, row(main, 0., 1.));
        let size = match self.page {
            Page::New => vec2(main.width(), main.height().max(430.)),
            Page::Library => vec2(main.width(), main.height().max(440.)),
            Page::Focus => vec2(main.width(), main.height().max(650.)),
            Page::Key(_) if self.prefs.view == View::Focus && main.width() < 760. => vec2(
                main.width(),
                (main.height() * 0.76).clamp(405., 625.) + 545.,
            ),
            Page::Key(_) => vec2(main.width().max(940.), main.height().max(620.)),
        };
        let mut viewport = child(ui, "mobile", main);
        egui::ScrollArea::both()
            .id_salt((std::mem::discriminant(&self.page), self.prefs.view as u8))
            .auto_shrink([false, false])
            .show(&mut viewport, |ui| {
                let (content, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                self.content(ui, content);
            });
    }
}
