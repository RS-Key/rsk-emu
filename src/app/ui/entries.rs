// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) fn list(ui: &mut Ui, rows: &[&Value], selected: &str, devices: bool) -> Option<String> {
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .id_salt("library list")
        .max_height(ui.available_height() * 0.43)
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.weak("No entries yet");
            }
            egui::Grid::new("entries")
                .num_columns(4)
                .spacing([20., 10.])
                .striped(true)
                .show(ui, |ui| {
                    for v in rows {
                        let name = v["name"].as_str().unwrap_or_default();
                        let active = selected == name || v["id"] == selected;
                        if ui.selectable_label(active, name).clicked() {
                            chosen = Some(v["id"].as_str().unwrap_or(name).into());
                        }
                        ui.label(if v["process"] == true {
                            State::from_status(v).caption().0
                        } else if devices {
                            sidebar::idle(v).0
                        } else {
                            "Saved"
                        });
                        ui.label(v["backend"].as_str().unwrap_or_default());
                        ui.monospace(v["board"].as_str().unwrap_or_default());
                        ui.end_row();
                    }
                });
        });
    ui.separator();
    chosen
}
