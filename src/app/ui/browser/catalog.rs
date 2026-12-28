// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[derive(Default)]
pub(in super::super) struct Browser {
    selected: String,
    confirm: bool,
}
impl Browser {
    pub fn selected_device(&self) -> Option<&str> {
        (!self.selected.is_empty()).then_some(&self.selected)
    }
    pub fn focus(&mut self, id: String) {
        self.selected = id;
        self.confirm = false;
    }
}
impl Desktop {
    pub(in super::super) fn browser_library(&mut self, ui: &mut Ui, content: Rect) {
        let mut area = child(ui, "library", inset(content.shrink(16.), 8.));
        let ui = &mut area;
        ui.spacing_mut().item_spacing.y = 8.;
        ui.heading("Library");
        let rows = self
            .saved
            .as_array()
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let lib = &mut self.library;
        if let Some(id) = entries::list(ui, &rows, &lib.selected, true) {
            lib.focus(id);
        }
        let Some(row) = rows.into_iter().find(|r| r["id"] == lib.selected) else {
            return;
        };
        ui.strong(&lib.selected);
        metadata::raw(ui, "Details", row);
        let name = lib.selected.clone();
        if self.devices.contains_key(Path::new(&name)) {
            if ui.button("Open").clicked() {
                self.select(name.into());
            }
        } else if lib.confirm {
            ui.label("Delete this saved key and its state?");
            if ui.button("Delete").clicked() {
                send(json!({"action":"delete","name":name}));
                lib.confirm = false;
            }
            if ui.button("Cancel").clicked() {
                lib.confirm = false;
            }
        } else {
            if ui.button("Start").clicked() {
                send(json!({"action":"open","name":name}));
            }
            if ui.button("Delete").clicked() {
                lib.confirm = true;
            }
        }
    }
}
