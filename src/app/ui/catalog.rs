// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use actions::{Action, Choice, Form};
use library::{Catalog, Kind, commands};

mod actions;
mod rows;

const TABS: [(Kind, &str); 3] = [
    (Kind::Device, "Devices"),
    (Kind::Snapshot, "Snapshots"),
    (Kind::Profile, "Profiles"),
];

#[derive(Default)]
pub(super) struct Browser {
    pub(super) updates: profile::history::Updates,
    pub(super) profiles: Option<profiles::Picker>,
    pub(super) draft: Option<form::Draft>,
    data: Value,
    tab: usize,
    selected: String,
    source: Option<String>,
    model: board::Preview,
    setup: Option<Result<editor::Setup>>,
    loading: Option<Job<editor::Setup>>,
    form: Option<Form>,
    notice: Option<(String, egui::Color32)>,
    building: connection::BuildProgress,
    job: Option<Job<(Action, Value)>>,
    scan: Option<Job<Value>>,
    next: Option<Instant>,
    reveal: bool,
    #[cfg(test)]
    fixture: bool,
}

fn entry_id(entry: &Value) -> &str {
    entry["id"]
        .as_str()
        .or_else(|| entry["name"].as_str())
        .unwrap_or_default()
}

impl Browser {
    #[cfg(test)]
    pub(super) fn fixture(data: Value) -> Self {
        Self {
            data,
            fixture: true,
            ..Default::default()
        }
    }

    fn kind(&self) -> Kind {
        TABS[self.tab].0
    }

    pub(super) fn hint(&self) -> &'static str {
        match self.kind() {
            Kind::Device => "Open a running key or start a saved device.",
            Kind::Snapshot => "Try a saved state on a copy or restore a stopped device.",
            Kind::Profile => "Choose a profile to configure a new key.",
        }
    }

    pub(super) fn cancel(&mut self) -> bool {
        if self.form.take().is_some() {
            self.notice = None;
            true
        } else {
            false
        }
    }

    fn select(&mut self, id: String) {
        self.selected = id;
        self.model = board::Preview::default();
        self.form = None;
        self.setup = None;
        self.loading = None;
        self.notice = None;
        self.reveal = !self.selected.is_empty();
    }

    pub(super) fn refresh(&mut self) {
        self.scan = None;
        self.next = None;
        self.setup = None;
        self.loading = None;
    }

    pub(super) fn browse(&mut self, kind: Kind) {
        self.select(String::new());
        self.source = None;
        self.tab = match kind {
            Kind::Device => 0,
            Kind::Snapshot => 1,
            Kind::Profile => 2,
        };
        self.next = None;
    }

    pub fn focus(&mut self, id: String) {
        self.browse(Kind::Device);
        self.select(id);
    }

    pub fn selected_device(&self) -> Option<&str> {
        if self.kind() == Kind::Device && library::object_id(&self.selected) {
            Some(&self.selected)
        } else {
            self.source.as_deref()
        }
    }

    fn poll(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if let Some(result) = Job::take(&mut self.scan) {
            match result {
                Ok(data) => {
                    if !self.selected.is_empty()
                        && !data[self.tab]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|e| entry_id(e) == self.selected)
                    {
                        self.select(String::new());
                    }
                    self.data = data;
                }
                Err(e) => self.notice = Some((format!("{e:#}"), BAD)),
            }
        }
        if let Some(result) = Job::take(&mut self.loading) {
            self.setup = Some(result);
        }
        if let Some(result) = Job::take(&mut self.job) {
            match result {
                Err(e) => self.notice = Some((format!("{e:#}"), BAD)),
                Ok((action, v)) => {
                    self.refresh();
                    if action != Action::Validate {
                        self.form = None;
                    }
                    if action == Action::Delete {
                        self.select(String::new());
                    }
                    if action == Action::Import
                        && let Some(id) = v["id"].as_str()
                    {
                        self.browse(match v["kind"].as_str() {
                            Some("snapshots") => Kind::Snapshot,
                            Some("profiles") => Kind::Profile,
                            _ => Kind::Device,
                        });
                        self.select(id.into());
                    }
                    self.notice = Some((action.success(&v), GOOD));
                    if let Some(control) = v["control"].as_str() {
                        return Some(control.into());
                    }
                }
            }
        }
        #[cfg(test)]
        if self.fixture {
            return None;
        }
        if self.job.is_none()
            && self.scan.is_none()
            && self.next.is_none_or(|t| Instant::now() >= t)
        {
            self.next = Some(Instant::now() + Duration::from_secs(3));
            self.scan = Some(Job::spawn(ctx, || {
                Ok(json!([
                    commands::devices()?,
                    commands::list(Kind::Snapshot)?,
                    commands::list(Kind::Profile)?
                ]))
            }));
        }
        if self.kind() == Kind::Profile
            && !self.selected.is_empty()
            && self.setup.is_none()
            && self.loading.is_none()
        {
            let id = self.selected.clone();
            self.loading = Some(Job::spawn(ctx, move || {
                Ok(editor::Editor::load(Some(Path::new(&format!("@{id}"))))?.setup())
            }));
        }
        None
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let head = band(ui, 36.);
        let mut kind = self.kind();
        tabs(ui, cell(head, 0., head.width() - 300.), &mut kind, &TABS);
        if kind != self.kind() {
            self.browse(kind);
        }
        if kind == Kind::Profile
            && button(
                ui,
                cell(head, head.width() - 288., 134.),
                "New profile",
                Icon::Add,
            )
            .clicked()
        {
            self.cancel();
            self.profiles = Some(profiles::Picker::direct(ui.ctx(), None));
        }
        if button(
            ui,
            cell(head, head.width() - 146., 102.),
            "Import…",
            Icon::Folder,
        )
        .clicked()
        {
            self.select(String::new());
            self.form = Some(Form::new(Action::Import, &Value::Null));
        }
        if tool(ui, tail(head, 36.), "Refresh", Icon::Refresh).clicked() {
            self.refresh();
        }
        ui.add_space(12.);
        if let Some(source) = self.source.as_deref() {
            let name = rows::source_name(&self.data, source).unwrap_or(source);
            let r = band(ui, 36.);
            label(
                ui,
                cell(r, 0., r.width() - 96.),
                format!("Snapshots of {name}"),
                body(),
                SUB,
            );
            if link(ui, tail(r, 80.), "Show all") {
                self.browse(Kind::Snapshot);
            }
            ui.add_space(8.);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, prefs: Preferences) -> Option<PathBuf> {
        let opened = self.poll(ui.ctx());
        let busy = self.job.is_some();
        ui.add_enabled_ui(!busy, |ui| self.toolbar(ui));
        if let Some((text, color)) = &self.notice {
            let text = self.building.message().unwrap_or(text);
            let bar = band(ui, 32.);
            let area = if busy {
                let indicator = cell(bar, 0., 20.);
                if prefs.animations && motion::permitted(ui.ctx()) {
                    egui::Spinner::new()
                        .color(tone(ui, BLUE))
                        .paint_at(ui, indicator.shrink2(vec2(0., 6.)));
                } else {
                    icon(ui, indicator.center(), Icon::Clock, BLUE);
                }
                rest(bar, 28.)
            } else {
                cell(bar, 0., bar.width() - 40.)
            };
            label(ui, area, text, small(), *color);
            ui.interact(area, ui.id().with("notice"), egui::Sense::hover())
                .on_hover_text(text);
            if !busy && tool(ui, tail(bar, 32.), "Dismiss", Icon::Close).clicked() {
                self.notice = None;
            }
            ui.add_space(6.);
        }
        if busy {
            ui.disable();
        }
        let action = egui::ScrollArea::vertical()
            .id_salt(("entries", self.tab, &self.source))
            .auto_shrink([false, false])
            .show(ui, |ui| self.entries(ui, prefs))
            .inner;
        if let Some(choice) = action {
            ui.ctx().request_repaint();
            return self.apply(ui.ctx(), choice).or(opened);
        }
        opened
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
