// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use library::{Catalog, Kind, commands};

fn start_from_library(mut key: NewKey) -> Result<Value> {
    key.free_button = true;
    profile::apply_desktop_input(&mut key)?;
    connection::start_key(key)
}

#[derive(Default)]
pub(super) struct Browser {
    pub(super) profiles: Option<profiles::Picker>,
    pub(super) draft: Option<form::Draft>,
    data: Value,
    tab: usize,
    selected: String,
    source: Option<String>,
    name: String,
    file: String,
    description: String,
    editing: String,
    confirm: bool,
    notice: String,
    job: Option<Job<Value>>,
    scan: Option<Job<Value>>,
    next: Option<Instant>,
}
impl Browser {
    #[cfg(test)]
    pub(super) fn fixture(data: Value) -> Self {
        Self {
            data,
            next: Some(Instant::now() + Duration::from_secs(60)),
            ..Default::default()
        }
    }

    fn reset_selection(&mut self) {
        self.selected.clear();
        self.source = None;
        self.confirm = false;
        self.name.clear();
        self.file.clear();
        self.notice.clear();
        self.next = None;
    }
    pub(super) fn browse(&mut self, kind: Kind) {
        self.reset_selection();
        self.tab = match kind {
            Kind::Device => 0,
            Kind::Snapshot => 1,
            Kind::Profile => 2,
        };
    }
    pub fn focus(&mut self, id: String) {
        self.reset_selection();
        self.tab = 0;
        self.selected = id;
    }
    pub fn selected_device(&self) -> Option<&str> {
        if self.tab == 0 && library::object_id(&self.selected) {
            Some(&self.selected)
        } else {
            self.source.as_deref()
        }
    }
    fn related(&mut self, id: String) {
        self.reset_selection();
        self.tab = 1;
        self.source = Some(id);
    }
    fn entries(&mut self, ui: &mut Ui) -> Option<Value> {
        let rows = self.data[self.tab]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| self.source.as_ref().is_none_or(|id| v["source_id"] == *id))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            let text = if self.data.is_null() && self.notice.is_empty() {
                "Loading library…"
            } else {
                [
                    "No saved devices. Turn off Temporary key when creating a key to keep it here.",
                    "No snapshots yet. Select a saved device to take a snapshot.",
                    "No profiles yet. Create a profile or import a TOML file.",
                ][self.tab]
            };
            let r = band(ui, 32.);
            label(ui, r, text, body(), SUB);
            return None;
        }
        egui::ScrollArea::vertical()
            .id_salt(("library list", self.tab))
            .max_height(192.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for v in &rows {
                    let name = v["name"].as_str().unwrap_or_default();
                    let id = v["id"].as_str().unwrap_or(name);
                    let active = self.selected == id;
                    let r = band(ui, 48.).shrink2(vec2(0., 2.));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let res = click(ui, r, id, name);
                    selected(ui, r, &res, active);
                    let text = inset(r, 12.);
                    let (status, color) = if v["process"] == true {
                        State::from_status(v).caption()
                    } else if self.tab == 0 {
                        sidebar::idle(v)
                    } else {
                        ("Saved", SUB)
                    };
                    let end = text.width() - 130.;
                    let width = (end * 0.44).round();
                    label(
                        ui,
                        cell(text, 0., width - 8.),
                        name,
                        strong(14.),
                        if active { BLUE } else { INK },
                    );
                    let detail = [v["backend"].as_str(), v["board"].as_str()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join("   ·   ");
                    label(
                        ui,
                        cell(text, width, end - width - 12.),
                        detail,
                        small(),
                        SUB,
                    );
                    badge(ui, tail(text, 130.), color, status);
                    if res.on_hover_text(name).clicked() {
                        self.selected = id.into();
                        self.confirm = false;
                        self.name.clear();
                    }
                }
            });
        rows.into_iter()
            .find(|r| {
                r["id"].as_str().or_else(|| r["name"].as_str()) == Some(self.selected.as_str())
            })
            .cloned()
    }
    pub fn show(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let mut opened = None;
        if let Some(result) = Job::take(&mut self.scan) {
            match result {
                Ok(data) => self.data = data,
                Err(e) => self.notice = format!("{e:#}"),
            }
        }
        if let Some(result) = Job::take(&mut self.job) {
            match result {
                Err(e) => self.notice = format!("{e:#}"),
                Ok(v) => {
                    self.notice = if let Some(backup) = v["backup"]["name"].as_str() {
                        format!("Previous state saved as {backup}")
                    } else {
                        if v["valid"] == true {
                            "Profile is valid".to_owned()
                        } else {
                            "Done".to_owned()
                        }
                    };
                    opened = v["control"].as_str().map(PathBuf::from);
                    self.next = None;
                    self.confirm = false;
                    if v["valid"] != true {
                        self.name.clear();
                        self.file.clear();
                    }
                }
            }
        }
        let mut job: Option<Box<dyn FnOnce() -> Result<Value> + Send>> = None;
        if self.job.is_some() {
            ui.disable();
        }
        let mut entry = None;
        sections::panel(ui, "", |ui, head| {
            let previous = self.tab;
            tabs(
                ui,
                cell(head, 0., head.width() - 260.),
                &mut self.tab,
                &[(0, "Devices"), (1, "Snapshots"), (2, "Profiles")],
            );
            if self.tab != previous {
                self.reset_selection();
            }
            if self.tab == 2
                && button(
                    ui,
                    cell(head, head.width() - 250., 136.),
                    "New profile",
                    Icon::Add,
                )
                .clicked()
            {
                self.profiles = Some(profiles::Picker::direct(ui.ctx(), None));
            }
            if button(ui, tail(head, 106.), "Refresh", Icon::Refresh).clicked() {
                self.next = None;
            }
            if let Some(source) = self.source.as_deref() {
                let name = self.data[0]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|r| r["id"] == source)
                    .and_then(|r| r["name"].as_str())
                    .unwrap_or(source);
                let r = band(ui, 36.);
                label(
                    ui,
                    cell(r, 0., r.width() - 96.),
                    format!("Snapshots of {name}"),
                    body(),
                    SUB,
                );
                if link(ui, tail(r, 72.), "Show all") {
                    self.reset_selection();
                }
            }
            entry = self.entries(ui);
        });
        let kind = [Kind::Device, Kind::Snapshot, Kind::Profile][self.tab];
        if !self.notice.is_empty() {
            ui.label(&self.notice);
            ui.add_space(12.);
        }
        if let Some(row) = &entry {
            let title = match kind {
                Kind::Device => "Selected device",
                Kind::Snapshot => "Selected snapshot",
                Kind::Profile => "Selected profile",
            };
            sections::panel(ui, title, |ui, head| {
                right(
                    ui,
                    head,
                    row["id"].as_str().unwrap_or("Temporary instance"),
                    SUB,
                );
                ui.spacing_mut().item_spacing.y = 8.;
                ui.spacing_mut().interact_size.y = 34.;
                ui.strong(row["name"].as_str().unwrap_or_default());
                metadata::raw(ui, "Details", row);
                if row["unavailable"] == true {
                    ui.colored_label(
                        tone(ui, AMBER),
                        "Check the device directory and access permissions.",
                    );
                }
                if row["interrupted"] == true {
                    ui.colored_label(tone(ui, AMBER), "Previous session interrupted. Check the key before continuing or restore a known snapshot.");
                }
                if row["reserved"] == true && row["process"] != true {
                    ui.weak("The key is in use. Waiting for the control endpoint.");
                    ui.disable();
                }
                if let Some(source) = row["source_id"].as_str() {
                    ui.weak(format!("Copied from {source}"));
                }
                if kind == Kind::Snapshot {
                    if let Some(id) = row["id"].as_str() {
                        let saved = row["description"].as_str().unwrap_or_default();
                        if self.editing != id {
                            self.editing = id.into();
                            self.description = saved.into();
                        }
                        ui.horizontal_wrapped(|ui| {
                            editor::column(ui, 52., egui::Label::new("Note"));
                            ui.add(
                                editor::input(&mut self.description, 360.)
                                    .hint_text("Optional note, no secrets"),
                            );
                            if ui
                                .add_enabled(
                                    self.description != saved,
                                    egui::Button::new("Save note"),
                                )
                                .clicked()
                            {
                                let text = self.description.clone();
                                let id = id.to_owned();
                                job = Some(Box::new(move || Catalog::open()?.describe(&id, &text)));
                            }
                        });
                    }
                    ui.label(format!(
                        "Firmware    {}    {}",
                        metadata::value(&row["revision"]),
                        metadata::value(&row["features"])
                    ));
                }
                ui.horizontal_wrapped(|ui| {
                    let mut key = defaults();
                    let id = row["id"].as_str().unwrap_or_default().to_owned();
                    if kind == Kind::Device
                        && !id.is_empty()
                        && ui.button("Related snapshots").clicked()
                    {
                        self.related(id.clone());
                    }
                    if kind == Kind::Profile && ui.button("Edit / export").clicked() {
                        self.profiles = Some(profiles::Picker::direct(ui.ctx(), Some(id.clone())));
                    }
                    if kind == Kind::Profile && ui.button("Configure new key").clicked() {
                        self.draft = Some(form::Draft::from_profile(&id, &self.name));
                    }
                    if let Some(control) = row["control"].as_str() {
                        if ui.button("Open").clicked() {
                            opened = Some(PathBuf::from(control))
                        }
                    } else {
                        let title = if kind == Kind::Device {
                            "Start"
                        } else {
                            "Start temporary copy"
                        };
                        if ui.button(title).clicked() {
                            match kind {
                                Kind::Device => key.device = Some(id.clone()),
                                Kind::Snapshot => key.snapshot = Some(id.clone()),
                                Kind::Profile => key.profile = Some(format!("@{id}").into()),
                            }
                            if kind != Kind::Device {
                                key.target.name = Some(format!("trial-{}", &id[..8]));
                            }
                            job = Some(Box::new(move || start_from_library(key)));
                        }
                    }
                });
            });
            if self.tab != 0 && kind == Kind::Device {
                return None;
            }
        }
        let named = entry.as_ref().is_some_and(|r| r["id"].is_string());
        let title = if named {
            "Manage selection"
        } else if kind == Kind::Profile {
            "Import profile"
        } else {
            "Import archive"
        };
        sections::panel(ui, title, |ui, _| {
            ui.spacing_mut().item_spacing.y = 8.;
            ui.spacing_mut().interact_size.y = 34.;
            if entry
                .as_ref()
                .is_some_and(|r| r["reserved"] == true && r["process"] != true)
            {
                ui.disable();
            }
            let width = if named {
                (ui.available_width() - 440.).clamp(182., 400.)
            } else {
                360.
            };
            ui.horizontal_wrapped(|ui| {
                editor::column(ui, 52., egui::Label::new("Name"));
                if ui
                    .add(editor::input(&mut self.name, width).hint_text(if named {
                        "New name or target device"
                    } else {
                        "Name for the import"
                    }))
                    .changed()
                {
                    self.confirm = false;
                }
                if let Some(row) = &entry
                    && let Some(s) = row["id"].as_str()
                {
                    let id = s.to_owned();
                    let name = self.name.clone();
                    ui.add_enabled_ui(!name.is_empty(), |ui| {
                        if kind == Kind::Snapshot && ui.button("Create and start").clicked() {
                            job = Some(Box::new(move || {
                                let saved =
                                    Catalog::open()?.duplicate(kind, &id, Kind::Device, &name)?;
                                let mut key = defaults();
                                key.device =
                                    Some(saved["id"].as_str().context("missing device ID")?.into());
                                start_from_library(key)
                                    .context("Saved in Library. Retry Start there")
                            }));
                        } else if kind == Kind::Device
                            && ui
                                .button("Save snapshot")
                                .on_hover_text("A running key will briefly disconnect")
                                .clicked()
                        {
                            job = Some(Box::new(move || commands::snapshot(&id, &name)));
                        } else if kind != Kind::Profile && ui.button("Create copy").clicked() {
                            job = Some(Box::new(move || {
                                Catalog::open()?.duplicate(kind, &id, Kind::Device, &name)
                            }));
                        } else if ui.button("Rename").clicked() {
                            job = Some(Box::new(move || Catalog::open()?.rename(kind, &id, &name)));
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                editor::column(ui, 52., egui::Label::new("File"));
                if ui
                    .add(
                        editor::input(&mut self.file, width).hint_text(if kind == Kind::Profile {
                            "Profile .toml"
                        } else {
                            "Private .rsk archive"
                        }),
                    )
                    .changed()
                {
                    self.confirm = false;
                }
                if kind == Kind::Profile {
                    let profile = path(&self.file).or_else(|| {
                        entry
                            .as_ref()?
                            .get("id")?
                            .as_str()
                            .map(|id| PathBuf::from(format!("@{id}")))
                    });
                    if ui
                        .add_enabled(
                            profile.is_some(),
                            egui::Button::new(if self.file.is_empty() {
                                "Validate selected"
                            } else {
                                "Validate file"
                            }),
                        )
                        .clicked()
                        && let Some(file) = profile
                    {
                        job = Some(Box::new(move || {
                            library::Operation::Profile {
                                command: commands::Profiles::Validate { file },
                            }
                            .execute()
                        }));
                    }
                }
                if ui
                    .add_enabled(
                        !self.file.is_empty() && !self.name.is_empty(),
                        egui::Button::new("Import"),
                    )
                    .clicked()
                {
                    let file = PathBuf::from(&self.file);
                    let name = self.name.clone();
                    job = Some(Box::new(move || {
                        if kind == Kind::Profile {
                            library::Operation::Profile {
                                command: commands::Profiles::Import { file, name },
                            }
                            .execute()
                        } else {
                            library::archive::import(&file, &name)
                        }
                    }));
                }
            });
            if let Some(row) = &entry
                && let Some(s) = row["id"].as_str()
            {
                ui.add_space(12.);
                let target = self.data[0].as_array().into_iter().flatten().find(|r| {
                    r["id"].is_string() && (r["id"] == self.name || r["name"] == self.name)
                });
                if kind == Kind::Snapshot {
                    ui.weak("Copies share the same USB identity. Use them one at a time.");
                    if let Some(t) = target {
                        ui.label(format!(
                            "Replace {} ({}) after saving a backup",
                            self.name,
                            t["id"].as_str().unwrap_or_default()
                        ));
                    }
                }
                if kind != Kind::Profile && !self.file.is_empty() {
                    ui.weak("Export includes private credentials. Keep this archive out of test reports.");
                }
                ui.checkbox(
                    &mut self.confirm,
                    "Confirm deletion, private export or replacement of a stopped key",
                );
                ui.add_enabled_ui(self.confirm, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let id = s.to_owned();
                        let file = PathBuf::from(&self.file);
                        if kind == Kind::Snapshot
                            && ui
                                .add_enabled(
                                    target.is_some_and(|t| t["process"] != true),
                                    egui::Button::new("Restore to named device"),
                                )
                                .clicked()
                            && let Some(target_id) = target.and_then(|t| t["id"].as_str())
                        {
                            let name = target_id.to_owned();
                            job = Some(Box::new(move || Catalog::open()?.restore(&name, &id)));
                        } else if kind != Kind::Profile
                            && ui
                                .add_enabled(
                                    !self.file.is_empty(),
                                    egui::Button::new("Export private copy"),
                                )
                                .clicked()
                        {
                            job =
                                Some(Box::new(move || library::archive::export(kind, &id, &file)));
                        } else if ui.button("Delete selected").clicked() {
                            job = Some(Box::new(move || Catalog::open()?.remove_entry(kind, &id)));
                        }
                    });
                });
            }
        });
        if self.job.is_none() {
            if let Some(work) = job {
                self.notice = "Working…".into();
                self.scan = None;
                self.job = Some(Job::spawn(ui.ctx(), work));
            } else if self.scan.is_none() && self.next.is_none_or(|t| Instant::now() >= t) {
                self.next = Some(Instant::now() + Duration::from_secs(3));
                self.scan = Some(Job::spawn(ui.ctx(), || {
                    Ok(json!([
                        commands::devices()?,
                        commands::list(Kind::Snapshot)?,
                        commands::list(Kind::Profile)?
                    ]))
                }));
            }
        }
        opened
    }
}
