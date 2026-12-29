// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use Action::*;

pub(super) enum Choice {
    Toggle(String),
    Related,
    Configure,
    Edit,
    Open(PathBuf),
    Begin(Action),
    Cancel,
    Submit(Action),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Import,
    Validate,
    Start,
    Rename,
    Snapshot,
    Copy,
    Create,
    Note,
    Restore,
    Export,
    Delete,
}

impl Action {
    pub(super) fn label(self) -> &'static str {
        match self {
            Import => "Import",
            Validate => "Validate profile",
            Start => "Start",
            Rename => "Rename",
            Snapshot => "Save snapshot",
            Copy => "Create copy",
            Create => "Create and start",
            Note => "Save note",
            Restore => "Restore device",
            Export => "Export private copy",
            Delete => "Delete",
        }
    }

    pub(super) fn success(self, result: &Value) -> String {
        if let Some(name) = result["backup"]["name"].as_str() {
            return format!("Device restored. Previous state saved as {name}");
        }
        let message = match self {
            Import => "Imported",
            Validate => "Profile is valid",
            Start | Create => "Key started",
            Rename => "Renamed to",
            Snapshot => "Snapshot saved",
            Copy => "Device created",
            Note => "Note saved",
            Restore => "Device restored",
            Export => "Private copy exported",
            Delete => "Deleted",
        };
        match result["name"].as_str() {
            Some(name) => format!("{message} · {name}"),
            None => message.into(),
        }
    }

    fn execute(
        self,
        kind: Kind,
        id: String,
        name: String,
        file: String,
        building: impl Fn(bool),
    ) -> Result<Value> {
        match self {
            Import if kind == Kind::Profile => library::Operation::Profile {
                command: commands::Profiles::Import {
                    file: file.into(),
                    name,
                },
            }
            .execute(),
            Import => library::archive::import(Path::new(&file), &name),
            Validate => library::Operation::Profile {
                command: commands::Profiles::Validate {
                    file: path(&file).unwrap_or_else(|| format!("@{id}").into()),
                },
            }
            .execute(),
            Rename => Catalog::open()?.rename(kind, &id, &name),
            Snapshot => commands::snapshot(&id, &name),
            Copy => Catalog::open()?.duplicate(kind, &id, Kind::Device, &name),
            Create => {
                let saved = Catalog::open()?.duplicate(kind, &id, Kind::Device, &name)?;
                start_from_library(
                    Kind::Device,
                    saved["id"].as_str().context("missing device ID")?,
                    building,
                )
                .context("Saved in Library. Retry Start there")
            }
            Note => Catalog::open()?.describe(&id, &name),
            Restore => Catalog::open()?.restore(&name, &id),
            Export => library::archive::export(kind, &id, Path::new(&file)),
            Delete => Catalog::open()?.remove_entry(kind, &id),
            Start => start_from_library(kind, &id, building),
        }
    }
}

fn start_from_library(kind: Kind, id: &str, building: impl Fn(bool)) -> Result<Value> {
    let mut key = defaults();
    match kind {
        Kind::Device => key.device = Some(id.into()),
        Kind::Snapshot => key.snapshot = Some(id.into()),
        Kind::Profile => key.profile = Some(format!("@{id}").into()),
    }
    if kind != Kind::Device {
        key.target.name = Some(format!(
            "trial-{}",
            id.get(..8).context("invalid entry ID")?
        ));
    }
    key.free_button = true;
    connection::prepare_key(&mut key, building)?;
    connection::start_key(key)
}

impl Browser {
    pub(super) fn apply(&mut self, ctx: &egui::Context, choice: Choice) -> Option<PathBuf> {
        let id = self.selected.clone();
        let kind = self.kind();
        match choice {
            Choice::Toggle(next) => self.select(if next == id { String::new() } else { next }),
            Choice::Related => {
                self.browse(Kind::Snapshot);
                self.source = Some(id);
            }
            Choice::Configure => {
                let mut draft = form::Draft::from_profile(&id, "");
                if let Some(Ok(setup)) = &self.setup {
                    draft.choose_profile(Some(&id), setup.preview());
                }
                self.draft = Some(draft);
            }
            Choice::Edit => self.profiles = Some(profiles::Picker::direct(ctx, Some(id))),
            Choice::Open(path) => return Some(path),
            Choice::Cancel => {
                self.cancel();
            }
            Choice::Begin(action) => {
                let entry = self.data[self.tab]
                    .as_array()?
                    .iter()
                    .find(|e| entry_id(e) == id)?;
                self.form = Some(Form::new(action, entry));
                self.reveal = true;
                self.notice = None;
            }
            Choice::Submit(action) => {
                let (name, file) = self
                    .form
                    .as_ref()
                    .map(|f| (f.text.clone(), f.file.clone()))
                    .unwrap_or_default();
                let status = if matches!(action, Start | Create) {
                    "Starting key…"
                } else {
                    "Working…"
                };
                self.notice = Some((status.into(), INK));
                let building = self.building.reporter(ctx);
                self.scan = None;
                self.job = Some(Job::spawn(ctx, move || {
                    Ok((action, action.execute(kind, id, name, file, building)?))
                }));
            }
        }
        None
    }
}

pub(super) struct Form {
    pub(super) action: Action,
    text: String,
    file: String,
    browse: Option<Job<Option<String>>>,
    error: String,
    confirmed: bool,
}

impl Form {
    pub(super) fn new(action: Action, entry: &Value) -> Self {
        let text = match action {
            Note => entry["description"].as_str(),
            Rename => entry["name"].as_str(),
            _ => None,
        };
        Self {
            action,
            text: text.unwrap_or_default().into(),
            file: String::new(),
            browse: None,
            error: String::new(),
            confirmed: false,
        }
    }

    fn destination(&mut self, ui: &mut Ui, devices: &Value) -> bool {
        let idle = devices.as_array().into_iter().flatten().filter(|e| {
            e["id"].is_string()
                && e["process"] != true
                && e["reserved"] != true
                && e["unavailable"] != true
        });
        if idle.clone().next().is_none() {
            self.confirmed = false;
            ui.weak("Stop a saved device before restoring a snapshot.");
            return false;
        }
        let target = idle.clone().find(|e| e["id"] == self.text);
        let title = target
            .and_then(|e| e["name"].as_str())
            .unwrap_or("Choose a stopped device");
        let before = self.text.clone();
        combo("destination", 290., title).show_ui(ui, |ui| {
            for e in idle {
                ui.selectable_value(
                    &mut self.text,
                    entry_id(e).to_owned(),
                    e["name"].as_str().unwrap_or_default(),
                );
            }
        });
        if before != self.text || target.is_none() {
            self.confirmed = false;
            return false;
        }
        ui.label(format!("{title}  ·  {}", self.text));
        true
    }

    fn file(&mut self, ui: &mut Ui, profile: bool) -> bool {
        if let Some(result) = Job::take(&mut self.browse) {
            match result {
                Ok(Some(file)) => self.file = file,
                Ok(None) => {}
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        let import = self.action == Import;
        let hint = if profile {
            "Profile .toml"
        } else if import {
            "Private archive .rsk"
        } else {
            "New file path ending in .rsk"
        };
        ui.horizontal(|ui| {
            editor::column(
                ui,
                86.,
                egui::Label::new(if import { "File" } else { "Destination" }),
            );
            let w = (ui.available_width() - if import { 50. } else { 0. }).min(480.);
            if ui
                .add(editor::input(&mut self.file, w).hint_text(hint))
                .changed()
            {
                self.confirmed = false;
                self.error.clear();
            }
            if import {
                let r = ui.allocate_space(vec2(34., 34.)).1;
                if tool(ui, r, "Choose file", Icon::Folder).clicked() && self.browse.is_none() {
                    self.error.clear();
                    self.browse = Some(dialogs::browse(ui.ctx(), dialogs::Kind::File));
                }
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(tone(ui, BAD), &self.error);
        }
        !self.file.trim().is_empty() && self.browse.is_none()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        kind: Kind,
        entry: &Value,
        devices: &Value,
    ) -> Option<Choice> {
        let profile = kind == Kind::Profile;
        let op = self.action;
        let name = entry["name"].as_str().unwrap_or_default();
        ui.spacing_mut().item_spacing.y = 8.;
        ui.spacing_mut().interact_size.y = 34.;
        let mut ready = true;
        let mut validate = false;
        if matches!(op, Import | Export) {
            ready = self.file(ui, profile);
            validate = op == Import && profile && ready;
        }
        if matches!(op, Import | Rename | Snapshot | Copy | Create | Note) {
            let (field, hint) = match op {
                Note => ("Note", "Optional note, no secrets"),
                Snapshot => ("Name", "Snapshot name"),
                Rename => ("New name", "New name"),
                Import => ("Name", "Name in Library"),
                _ => ("Name", "New device name"),
            };
            ui.horizontal(|ui| {
                editor::column(ui, 86., egui::Label::new(field));
                ui.add(
                    editor::input(&mut self.text, ui.available_width().min(480.)).hint_text(hint),
                );
            });
            ready &= if op == Note {
                self.text != entry["description"].as_str().unwrap_or_default()
            } else {
                !self.text.trim().is_empty() && (op != Rename || self.text != name)
            };
        }
        if op == Snapshot && entry["process"] == true {
            ui.colored_label(tone(ui, AMBER), "This key will briefly disconnect.");
        }
        if op == Restore {
            ready = self.destination(ui, devices);
        }
        let warning = match op {
            Restore => {
                Some("Replace the selected device’s state after saving a backup.".to_owned())
            }
            Export => Some(
                "Include private credentials. Keep this archive out of test reports.".to_owned(),
            ),
            Delete => Some(format!("Permanently delete {name} from the library.")),
            _ => None,
        };
        if let Some(warning) = warning {
            if op != Restore {
                ui.weak(format!("ID   {}", entry_id(entry)));
            }
            ui.add_enabled(ready, egui::Checkbox::new(&mut self.confirmed, warning));
            ready &= self.confirmed;
        }
        let bar = band(ui, 34.);
        let width = if op == Export { 164. } else { 146. };
        let bg = match op {
            Delete => BAD,
            Restore | Export => AMBER,
            _ => PRIMARY,
        };
        let primary = cell(bar, 0., width);
        let mut submit = child(ui, "submit", primary);
        if !ready {
            submit.disable();
        }
        if control(&mut submit, primary, op.label(), Icon::None, bg).clicked() {
            return Some(Choice::Submit(op));
        }
        if button(ui, cell(bar, width + 8., 88.), "Cancel", Icon::None).clicked() {
            return Some(Choice::Cancel);
        }
        if validate && link(ui, cell(bar, width + 116., 112.), "Validate file") {
            return Some(Choice::Submit(Validate));
        }
        None
    }
}
