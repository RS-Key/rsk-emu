// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use std::io::Write;

const SELECTION: &str = "selected-device";

pub(super) struct Discovery {
    pub paths: Vec<PathBuf>,
    pub saved: Result<Value>,
    pub updates: Result<profile::history::Updates>,
}

pub(super) fn discover() -> Result<Discovery> {
    Ok(Discovery {
        paths: endpoints()?,
        saved: library::commands::list(library::Kind::Device),
        updates: profile::history::updates(),
    })
}

pub(super) fn remember(root: &Path, id: &str) -> Result<()> {
    ensure!(library::object_id(id), "invalid device ID");
    store::private(root)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(id.as_bytes())?;
    file.persist(root.join(SELECTION))?;
    Ok(())
}

pub(super) fn previous(root: &Path) -> Option<String> {
    let path = root.join(SELECTION);
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() != 32 {
        return None;
    }
    std::fs::read_to_string(path)
        .ok()
        .filter(|s| library::object_id(s))
}

pub(super) fn idle(row: &Value) -> (&'static str, egui::Color32) {
    if row["reserved"] == true {
        ("In use", SUB)
    } else if row["unavailable"] == true {
        State::Unavailable.caption()
    } else if row["interrupted"] == true {
        ("Interrupted", AMBER)
    } else {
        State::Stopped.caption()
    }
}

enum Selection {
    Live(PathBuf),
    Saved(String),
}

#[derive(Default)]
struct Highlight {
    target: Option<(egui::Id, Rect)>,
    clicked: bool,
}

impl Highlight {
    fn track(&mut self, res: &egui::Response, active: bool) -> bool {
        // A click can precede the old selection in the same frame.
        if res.clicked() || active && !self.clicked {
            self.target = Some((res.id, res.rect));
            self.clicked = res.clicked();
        }
        res.clicked()
    }
}

fn hover(ui: &Ui, r: Rect, res: &egui::Response, active: bool) {
    let hover = motion(ui, res.id, !active && (res.hovered() || res.has_focus()));
    if !active && hover > 0. {
        ui.painter()
            .rect_filled(r, 8, tone(ui, RAISED).gamma_multiply(hover));
    }
    if res.has_focus() {
        outline(ui, r, BLUE);
    }
}

fn heading(ui: &mut Ui, title: &str, count: usize) {
    let r = inset(band(ui, 36.), 16.);
    label(ui, r, title, small(), SUB);
    right(ui, r, &count.to_string(), MUTED);
}

fn item(
    ui: &mut Ui,
    name: &str,
    details: &Value,
    pico: bool,
    state: (&str, egui::Color32),
    active: bool,
    id: &str,
) -> egui::Response {
    let r = inset(band(ui, 65.), 10.).shrink2(vec2(0., 1.));
    let res = click(ui, r, id, name);
    hover(ui, r, &res, active);
    let sym = if board::display_model(details)
        || details["board"].as_str().is_some_and(|b| b != "default")
    {
        Icon::Display
    } else if pico {
        Icon::Usb
    } else {
        Icon::Board
    };
    icon(
        ui,
        r.left_center() + vec2(20., 0.),
        sym,
        if active { BLUE } else { SUB },
    );
    let info = cell(r, 41., r.width() - 63.);
    label(
        ui,
        row(info, 11., 21.),
        name,
        strong(14.),
        if active { BLUE } else { INK },
    );
    let (caption_text, color) = state;
    ui.painter()
        .circle_filled(r.right_center() - vec2(15., 0.), 3.5, tone(ui, color));
    let caption = if details["backend"].is_string() {
        format!("{caption_text}  ·  {}", backend(details))
    } else {
        caption_text.to_owned()
    };
    let status = row(info, 33., 20.);
    if details["backend"].is_string() {
        icon(
            ui,
            status.left_center() + vec2(7., 0.),
            shell::engine(details),
            SUB,
        );
        label(
            ui,
            rest(status, 19.),
            if status.width() < 138. {
                caption_text.to_owned()
            } else {
                format!("{} · {caption_text}", backend(details))
            },
            egui::FontId::proportional(12.),
            SUB,
        );
    } else {
        badge(ui, status, color, caption_text);
    }
    res.on_hover_text(format!("{name}\n{id}\n{caption}"))
}

impl Desktop {
    pub(super) fn selected_id(&self) -> Option<&str> {
        match &self.page {
            Page::Key(p) => self.devices.get(p)?.status["device_id"].as_str(),
            Page::Library | Page::Focus | Page::Workbench | Page::Recordings(_) => {
                self.library.selected_device()
            }
            _ => None,
        }
    }

    pub(super) fn update_saved(&mut self, rows: Value) {
        if let Some(id) = self.resume.take()
            && matches!(self.page, Page::Focus)
            && rows
                .as_array()
                .is_some_and(|items| items.iter().any(|r| r["id"] == id))
        {
            self.library.focus(id);
        }
        self.saved = rows;
    }

    pub(super) fn running(&self) -> Option<&Device> {
        self.last
            .as_ref()
            .and_then(|path| self.devices.get(path))
            .filter(|d| d.active())
            .or_else(|| self.library.selected_device().and_then(|id| self.live(id)))
            .or_else(|| self.devices.values().find(|d| d.active()))
    }

    // Discovery and the first status replies arrive on separate frames. Give
    // the remembered key a chance to answer before picking another key.
    pub(super) fn sync_running(&mut self) -> bool {
        let focus = matches!(self.page, Page::Focus);
        match &self.page {
            Page::Focus => {
                if self.startup.is_some_and(|until| Instant::now() < until) {
                    let pending = self.devices.values().any(|d| d.present && d.connecting());
                    let preferred = self.library.selected_device();
                    if self.saved.is_null() && self.scan_error.is_empty()
                        || pending && self.running().is_none()
                        || pending && preferred.is_some_and(|id| self.live(id).is_none())
                    {
                        return false;
                    }
                }
                self.startup = None;
            }
            Page::Key(p) => {
                if self
                    .devices
                    .get(p)
                    .is_some_and(|d| d.active() || d.connecting())
                {
                    return false;
                }
            }
            Page::Report if self.report.is_some() => return false,
            Page::Workbench | Page::Report => {
                if self.opening.is_some() || self.running().is_none() {
                    return false;
                }
            }
            Page::Library | Page::Recordings(_) | Page::New => return false,
        }
        if let Some(key) = self.running() {
            self.select(key.path.clone());
            if focus {
                self.prefs.view = View::Focus;
            }
            true
        } else {
            self.last = None;
            if !focus {
                self.page = Page::idle(self.prefs.view);
            }
            !focus
        }
    }

    fn live(&self, id: &str) -> Option<&Device> {
        self.devices
            .values()
            .find(|d| d.active() && d.status["device_id"] == id)
    }

    pub(super) fn saved_keys(&self) -> &[Value] {
        self.saved.as_array().map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn sidebar_navigation(&mut self, ui: &mut Ui) {
        // Keep room for a saved and a temporary key at the minimum window height.
        let (row_height, divider_height) = if ui.available_height() < 430. {
            (34., 18.)
        } else {
            (40., 27.)
        };
        let report = if self.report.is_some() { 38. } else { 0. };
        let height = ui.available_height()
            - divider_height
            - row_height * Section::ALL.len() as f32
            - report;
        // Reserve the background before either group paints its labels.
        let background = ui.painter().add(egui::Shape::Noop);
        let keys = egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let current = self.key_rows(ui);
                if !self.scan_error.is_empty() {
                    ui.colored_label(tone(ui, BAD), &self.scan_error);
                }
                current
            });
        let mut selection = Highlight::default();
        let divider = band(ui, divider_height);
        line(
            ui,
            inset(row(divider, 0., (divider_height / 2.).ceil()), 12.),
        );

        let key = match &self.page {
            Page::Key(path) => self.devices.get(path).filter(|d| d.active()),
            _ => self.running(),
        };
        let selected = self.section();
        let mut chosen = None;
        for section in Section::ALL {
            let (name, glyph) = section.label();
            let r = inset(band(ui, row_height), 10.).shrink2(vec2(0., 1.));
            let mut entry = child(ui, section, r);
            let per_key = matches!(
                section,
                Section::Settings | Section::Events | Section::Tests
            );
            if per_key && key.is_none() {
                entry.disable();
            }
            let mut res = click(&mut entry, r, "open", name);
            if per_key {
                res = match key {
                    Some(d) => res.on_hover_ui(|ui| {
                        ui.label(format!("{name} · {}", d.name()));
                    }),
                    None => res.on_disabled_hover_text("Start a key to use this action."),
                };
            }
            let active = Some(section) == selected;
            hover(&entry, r, &res, active);
            let color = if active {
                BLUE
            } else if res.hovered() || res.has_focus() {
                INK
            } else {
                SUB
            };
            icon(
                &entry,
                r.left_center() + vec2(20., 0.),
                glyph,
                if res.hovered() { BLUE } else { color },
            );
            label(&entry, rest(r, 41.), name, body(), color);
            if section == Section::Events
                && let Some(d) = key
            {
                counter(
                    &entry,
                    tail(inset(r, 12.), 38.),
                    &d.inspector.len().to_string(),
                );
            }
            if selection.track(&res, active) {
                chosen = Some(section);
            }
        }
        let target = selection.target.or_else(|| {
            let (id, rect) = keys.inner?;
            let visible = rect.intersect(keys.inner_rect);
            visible.is_positive().then_some((id, visible))
        });
        if let Some(r) = motion::sidebar_row(ui, target) {
            ui.painter()
                .set(background, egui::Shape::rect_filled(r, 8, tone(ui, PICK)));
        }
        if let Some(section) = chosen {
            self.open_section(section);
        }
        if self.report.is_some() {
            let a = band(ui, report);
            if link(ui, inset(a, 20.), "Recorded session") {
                self.page = Page::Report;
            }
        }
    }

    pub(super) fn key_list(&mut self, ui: &mut Ui) {
        let background = ui.painter().add(egui::Shape::Noop);
        if let Some((_, r)) = self.key_rows(ui) {
            ui.painter()
                .set(background, egui::Shape::rect_filled(r, 8, tone(ui, PICK)));
        }
    }

    fn key_rows(&mut self, ui: &mut Ui) -> Option<(egui::Id, Rect)> {
        let mut selection = Highlight::default();
        let saved = self.saved_keys();
        let mut chosen = None;
        if !saved.is_empty() {
            heading(ui, "Saved keys", saved.len());
        }
        for v in saved {
            let Some(id) = v["id"].as_str() else { continue };
            let live = self.live(id);
            let name = v["name"].as_str().unwrap_or_default();
            let state = live.map_or_else(|| idle(v), |d| d.state().caption());
            let active = self.selected_id() == Some(id);
            let res = item(
                ui,
                name,
                live.map_or(v, |d| &d.status),
                live.and_then(|d| d.board.pico).unwrap_or(self.prefs.pico),
                state,
                active,
                id,
            );
            if selection.track(&res, active) {
                chosen = Some(match live {
                    Some(d) => Selection::Live(d.path.clone()),
                    None => Selection::Saved(id.to_owned()),
                });
            }
        }
        let running = self.running().is_some();
        let other = self.devices.values().filter(|d| {
            running
                && (d.present || self.current(&d.path))
                && !saved.iter().any(|v| v["id"] == d.status["device_id"])
        });
        for (temporary, title) in [(true, "Temporary keys"), (false, "Other keys")] {
            let group = other.clone().filter(|d| d.temporary() == temporary);
            let count = group.clone().count();
            if count == 0 {
                continue;
            }
            heading(ui, title, count);
            for d in group {
                let active = self.current(&d.path);
                let res = item(
                    ui,
                    d.name(),
                    &d.status,
                    d.board.pico.unwrap_or(self.prefs.pico),
                    d.state().caption(),
                    active,
                    &d.path.to_string_lossy(),
                );
                if selection.track(&res, active) {
                    chosen = Some(Selection::Live(d.path.clone()));
                }
            }
        }
        match chosen {
            Some(Selection::Live(path)) => {
                if self.prefs.view == View::Workbench
                    && let Some(d) = self.devices.get_mut(&path)
                {
                    d.tab = Tab::Workspace;
                }
                self.select(path);
            }
            Some(Selection::Saved(id)) => {
                self.library.focus(id);
                self.page = Page::Library;
            }
            None => {}
        }
        selection.target
    }
}

#[cfg(test)]
#[path = "sidebar_tests.rs"]
mod tests;
