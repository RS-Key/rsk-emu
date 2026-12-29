// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

impl Draft {
    pub(super) fn device(&mut self, ui: &mut Ui, default_pico: bool) {
        let small_window = ui.ctx().screen_rect().height() < 790.;
        let key = band(ui, if small_window { 22. } else { 26. });
        label(ui, key, "Key name", small(), INK);
        let r = band(ui, 35.);
        if let Some(p) = &self.key.target.control {
            label(ui, r, p.display().to_string(), mono(), INK);
        } else if input(ui, r, &mut self.name, "e.g. passkey-lab").changed() {
            self.error.clear();
        }
        ui.add_space(8.);
        let profile = band(ui, 30.);
        label(ui, profile, "Device profile", small(), INK);
        let browse = tail(profile, 142.);
        icon(
            ui,
            browse.left_center() + vec2(8., 0.),
            Icon::Profiles,
            BLUE,
        );
        if link(ui, rest(browse, 19.), "Browse profiles") {
            self.browse = Some(library::Kind::Profile);
        }
        let field = band(ui, 35.);
        if input(
            ui,
            cell(field, 0., field.width() - 43.),
            &mut self.profile,
            "Default firmware, profile path or @name",
        )
        .changed()
        {
            self.changed(File::Profile);
        }
        if button(ui, tail(field, 35.), "", Icon::Folder)
            .on_hover_text("Choose profile file")
            .clicked()
        {
            self.submit(
                "Choosing path…",
                Job::spawn(ui.ctx(), || {
                    Ok(Completion::Chosen(
                        File::Profile,
                        dialogs::pick(Kind::File)?,
                    ))
                }),
            );
        }
        let r = band(ui, 36.);
        for (op, x, w, name) in [
            (ProfileAction::Preview, 0., 66., "Preview"),
            (ProfileAction::Copy, 78., 85., "Edit a copy"),
            (ProfileAction::Create, 170., 117., "Create profile"),
        ] {
            let source = if op == ProfileAction::Create {
                None
            } else {
                path(&self.profile)
            };
            let a = cell(r, x, w);
            let res = click(ui, a, name, name);
            label(ui, a, name, small(), if res.hovered() { INK } else { BLUE });
            if res.has_focus() {
                outline(ui, a, BLUE);
            }
            if res.clicked() {
                let display = self.display();
                self.submit(
                    "Opening profile…",
                    Job::spawn(ui.ctx(), move || {
                        let form = editor::Editor::for_board(source.as_deref(), display)?;
                        Ok(if op == ProfileAction::Preview {
                            Completion::Preview(form.preview())
                        } else {
                            Completion::Edit(Box::new(form))
                        })
                    }),
                );
            }
        }
        if let Some(p) = &self.preview {
            let info = band(ui, 26.);
            label(ui, info, &p.summary, small(), SUB);
            ui.interact(info, ui.id().with("preview"), egui::Sense::hover())
                .on_hover_text(&p.summary);
        }
        if !self.profile.is_empty() {
            ui.weak("Use a new name to apply an updated profile. Saved keys keep their state.");
        }
        let fixed = !self.profile.is_empty() || !self.restore.is_empty();
        let unknown = fixed && self.preview.is_none();
        let lcd = self.display();
        let selected = self.pico.unwrap_or(default_pico);
        if let Some(kind) = draft::cards(ui, small_window, fixed, unknown, lcd, selected) {
            let display = kind == board::Kind::Display;
            let pico = kind == board::Kind::Pico;
            if display != lcd {
                self.key.board = display.then(|| "display".into());
                self.preview = None;
                self.reset_build();
            }
            self.pico = Some(pico);
        }
        let title = band(ui, 30.);
        label(ui, title, "Backend", small(), INK);
        let old = self.key.backend;
        let a = band(ui, 35.);
        dropdown(
            ui,
            a,
            "backend",
            backend(&json!({"backend":self.key.backend.name()})),
            |ui| {
                ui.selectable_value(&mut self.key.backend, Backend::Native, "Native");
                ui.selectable_value(&mut self.key.backend, Backend::Picoem, "Picoem");
            },
        );
        if old != self.key.backend {
            self.reset_build();
        }
        let hint = band(ui, 32.);
        label(
            ui,
            hint,
            if self.key.backend == Backend::Native {
                "Run the applets on the host."
            } else {
                "Run the firmware on an emulated RP2350."
            },
            small(),
            SUB,
        );
    }
}
