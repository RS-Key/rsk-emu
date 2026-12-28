// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[derive(Default)]
pub(in super::super) struct Draft {
    pub image: String,
    name: String,
    kind: Option<board::Kind>,
    keep: bool,
    native: bool,
}
impl Draft {
    pub fn new_key(prefs: Preferences) -> Self {
        Self::for_board(
            prefs,
            if prefs.picoem {
                board::Kind::Display
            } else if prefs.pico {
                board::Kind::Pico
            } else {
                board::Kind::One
            },
        )
    }
    pub fn for_board(prefs: Preferences, kind: board::Kind) -> Self {
        Self {
            kind: Some(kind),
            keep: prefs.keep,
            ..Self::default()
        }
    }
    pub fn busy(&self) -> bool {
        false
    }
    pub fn show(&mut self, ui: &mut Ui, r: Rect, saved: &Value) -> bool {
        let draft::Layout {
            mut page,
            r,
            area,
            picture,
            width,
            foot,
            close,
            short,
        } = draft::layout(ui, r, false);
        let display = self.kind == Some(board::Kind::Display);
        let pico = self.kind == Some(board::Kind::Pico);
        let native = !display && self.native;
        let backend = if native { "Native" } else { "Picoem" };
        let narrow = width == 0.;
        if !narrow {
            board::preview(&page, picture, display, pico, backend);
        }
        let fields = inset(rest(area, width), if narrow { 12. } else { 28. });
        let mut body_ui = child(&mut page, "form", below(fields, 18.));
        egui::ScrollArea::vertical().show(&mut body_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.visuals_mut().extreme_bg_color = tone(ui, EDIT);
            let key = band(ui, 26.);
            label(ui, key, "Key name", small(), INK);
            let r = band(ui, 35.);
            input(ui, r, &mut self.name, "e.g. passkey-lab");
            ui.add_space(8.);
            if let Some(kind) = draft::cards(ui, short && !narrow, false, false, display, pico) {
                self.kind = Some(kind);
            }
            let a = band(ui, 36.);
            label(ui, a, "Backend", small(), INK);
            if !display {
                dropdown(
                    ui,
                    field_rect(a, 184.),
                    "engine",
                    if native {
                        "Native · Built in"
                    } else {
                        "Picoem · Latest"
                    },
                    |ui| {
                        ui.selectable_value(&mut self.native, false, "Picoem · Latest");
                        ui.selectable_value(&mut self.native, true, "Native · Built in");
                    },
                );
            } else {
                right(ui, a, backend, SUB);
                let a = band(ui, 35.);
                let custom = !self.image.is_empty();
                let pick = if custom {
                    cell(a, 0., a.width() - 40.)
                } else {
                    a
                };
                let name = if custom {
                    &self.image
                } else {
                    "Latest display UF2 · Change"
                };
                if button(ui, pick, name, Icon::Folder).clicked() {
                    send(json!({"action":"pick"}));
                }
                if custom && tool(ui, tail(a, 36.), "Use latest UF2", Icon::Close).clicked() {
                    self.image.clear();
                }
            }
            let a = band(ui, 45.);
            switch(ui, a, "Keep in library", &mut self.keep);
        });
        line(ui, area);
        let bar = inset(footer(r, foot), if narrow { 8. } else { 20. });
        let name = self.name.trim();
        let valid = !name.is_empty()
            && name.len() <= 48
            && !name.contains('/')
            && !saved
                .as_array()
                .is_some_and(|rows| rows.iter().any(|r| r["name"] == name));
        let save = self.keep;
        let draft::Actions {
            cancel,
            create,
            launch,
            summary,
        } = draft::actions(&mut page, bar, foot, save, !valid);
        if create || launch {
            send(
                json!({"action":"new","name":name,"display":display,"native":native,"custom":!self.image.is_empty(),"pico":pico,"keep":save,"launch":launch}),
            );
        }
        if narrow {
            return cancel || close || create;
        }
        if !valid && !name.is_empty() {
            label(
                ui,
                summary,
                "Choose a unique name up to 48 bytes without /",
                small(),
                AMBER,
            );
        } else {
            label(
                ui,
                summary,
                format!(
                    "{name}    ·    {backend}    ·    {}",
                    if display {
                        "Touchscreen"
                    } else {
                        "Button-only"
                    }
                ),
                small(),
                INK,
            );
        }
        cancel || close || create
    }
}
