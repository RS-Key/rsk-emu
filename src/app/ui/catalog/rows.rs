// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::collapsing_header::CollapsingState;

pub(super) fn source_name<'a>(data: &'a Value, id: &str) -> Option<&'a str> {
    data.as_array()?
        .iter()
        .take(2)
        .filter_map(Value::as_array)
        .flatten()
        .find(|e| e["id"] == id)?["name"]
        .as_str()
}

fn info<'a>(entry: &'a Value, key: &str) -> &'a Value {
    entry.get(key).unwrap_or(&entry["build"][key])
}

fn heading(ui: &mut Ui, kind: Kind, entry: &Value, active: bool, updated: bool) -> bool {
    let area = band(ui, 56.);
    let name = entry["name"].as_str().unwrap_or_default();
    let response = click(ui, area, "expand", name);
    let color = if active {
        BLUE
    } else if response.hovered() || response.has_focus() {
        INK
    } else {
        SUB
    };
    let bar = inset(area, 14.);
    let (symbol, tint) = match kind {
        Kind::Device => (Icon::Board, BLUE),
        Kind::Snapshot => (Icon::Clock, TEAL),
        Kind::Profile => (Icon::Profiles, VIOLET),
    };
    let mark = Rect::from_center_size(bar.left_center() + vec2(16., 0.), vec2(32., 32.));
    ui.painter()
        .rect_filled(mark, 8, tone(ui, SIDE).lerp_to_gamma(tone(ui, tint), 0.14));
    icon(ui, mark.center(), symbol, tint);
    let text = rest(bar, 46.);
    let end = text.width() - 158.;
    let detail = match kind {
        Kind::Device | Kind::Snapshot => {
            let board = info(entry, "board").as_str().map(hardware::board_name);
            [board, entry.get("backend").map(|_| backend(entry))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("   ·   ")
        }
        Kind::Profile => String::new(),
    };
    let width = if detail.is_empty() { end } else { end * 0.52 };
    label(
        ui,
        cell(text, 0., width - 10.),
        name,
        strong(15.),
        if active || response.hovered() {
            BLUE
        } else {
            INK
        },
    );
    if updated {
        profile_changes::badge(ui, cell(text, width, end - width - 8.));
    } else if !detail.is_empty() {
        label(
            ui,
            cell(text, width, end - width - 8.),
            detail,
            small(),
            SUB,
        );
    }
    let status = cell(text, end, 126.);
    if kind == Kind::Device {
        let (caption, tint) = if entry["process"] == true {
            State::from_status(entry).caption()
        } else {
            sidebar::idle(entry)
        };
        badge(ui, status, tint, caption);
    } else if let Some(time) = entry["created"]
        .as_u64()
        .and_then(|secs| std::time::UNIX_EPOCH.checked_add(Duration::from_secs(secs)))
    {
        right(ui, status, &recordings::age(time), SUB);
    }
    icon(
        ui,
        bar.right_center() - vec2(8., 0.),
        if active { Icon::Down } else { Icon::Next },
        color,
    );
    if response.has_focus() {
        outline(ui, area, BLUE);
    }
    response.on_hover_text(name).clicked()
}

fn field_line(ui: &mut Ui, r: Rect, name: &str, text: &str) {
    label(ui, cell(r, 0., 102.), name, small(), SUB);
    label(ui, rest(r, 106.), text, body(), INK);
    ui.interact(r, ui.id().with(("value", name)), egui::Sense::hover())
        .on_hover_text(text);
}

fn preview(
    ui: &mut Ui,
    model: &mut board::Preview,
    prefs: Preferences,
    entry: &Value,
    setup: Option<&Result<editor::Setup>>,
    kind: Kind,
    data: &Value,
) {
    let r = band(ui, 108.);
    let art = cell(r, 0., 112.);
    let text = rest(r, 132.);
    let board = if kind == Kind::Profile {
        match setup {
            Some(Ok(s)) => {
                let usb = row(text, 38., 30.);
                label(ui, cell(usb, 0., 102.), "USB", small(), SUB);
                let mut x = 106.;
                for interface in &s.interfaces {
                    let chip = cell(usb, x, 58.).shrink2(vec2(0., 4.));
                    ui.painter().rect_filled(chip, 5, tone(ui, PICK));
                    ui.painter().text(
                        chip.center(),
                        egui::Align2::CENTER_CENTER,
                        interface.to_ascii_uppercase(),
                        strong(12.),
                        tone(ui, BLUE),
                    );
                    x += 64.;
                }
                let setup = if s.functions.is_empty() {
                    "Factory defaults".to_owned()
                } else {
                    s.functions
                        .iter()
                        .map(|name| editor::app_label(name))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                field_line(ui, row(text, 70., 30.), "Setup", &setup);
                Some(s.board.as_str())
            }
            _ => {
                let (message, c) = if setup.is_some() {
                    (
                        "Cannot preview this profile. Use Validate profile to check it.",
                        AMBER,
                    )
                } else {
                    ("Reading profile…", SUB)
                };
                label(ui, text, message, body(), c);
                None
            }
        }
    } else {
        let revision = info(entry, "revision").as_str().unwrap_or("Not reported");
        field_line(ui, row(text, 38., 30.), "Firmware", revision);
        if let Some(source) = entry["source_id"].as_str() {
            field_line(
                ui,
                row(text, 70., 30.),
                "Copied from",
                source_name(data, source).unwrap_or(source),
            );
        } else {
            field_line(
                ui,
                row(text, 70., 30.),
                "Features",
                &metadata::value(info(entry, "features")),
            );
        }
        info(entry, "board").as_str().or_else(|| {
            entry["panel"]
                .as_bool()
                .map(|panel| if panel { profile::DISPLAY } else { "default" })
        })
    };
    ui.painter().rect_filled(art, 8, tone(ui, FIELD));
    if let Some(board) = board {
        let display = board != "default";
        let mut canvas = child(ui, "preview", art);
        model.show(
            &mut canvas,
            art.shrink(8.),
            board::face(display, prefs.pico).0,
        );
        field_line(ui, row(text, 6., 30.), "Board", hardware::board_name(board));
    } else {
        icon(ui, art.center(), Icon::Chip, MUTED);
        if kind != Kind::Profile {
            field_line(ui, row(text, 6., 30.), "Board", metadata::board(entry));
        }
    }
}

fn more(ui: &mut Ui, r: Rect, kind: Kind) -> Option<Choice> {
    let trigger = button(ui, r, "More", Icon::More);
    let mut choice = None;
    style::menu(&trigger).show(|ui| {
        ui.set_width(214.);
        ui.spacing_mut().item_spacing.y = 2.;
        let mut item = |ui: &mut Ui, action: Action, glyph: Icon| {
            if workspace::menu_item(ui, action.label(), glyph, action == Action::Delete) {
                choice = Some(if action == Action::Validate {
                    Choice::Submit(action)
                } else {
                    Choice::Begin(action)
                });
                ui.close();
            }
        };
        match kind {
            Kind::Device => item(ui, Action::Copy, Icon::Copy),
            Kind::Snapshot => {
                item(ui, Action::Create, Icon::Run);
                item(ui, Action::Restore, Icon::Refresh);
            }
            Kind::Profile => item(ui, Action::Validate, Icon::Check),
        }
        item(ui, Action::Rename, Icon::Settings);
        if kind != Kind::Profile {
            item(ui, Action::Export, Icon::Lock);
        }
        ui.separator();
        item(ui, Action::Delete, Icon::Close);
    });
    choice
}

fn actions(ui: &mut Ui, kind: Kind, entry: &Value) -> Option<Choice> {
    let bar = band(ui, 34.);
    let mut choice = None;
    let mut buttons = |name: &str, width: f32, symbol: Icon, primary: bool, offset: f32| {
        control(
            ui,
            cell(bar, offset, width),
            name,
            symbol,
            if primary { PRIMARY } else { RAISED },
        )
        .clicked()
    };
    match kind {
        Kind::Device => {
            if let Some(path) = entry["control"].as_str() {
                if buttons("Open", 100., Icon::Next, true, 0.) {
                    choice = Some(Choice::Open(path.into()));
                }
            } else if entry["id"].is_string() && buttons("Start", 100., Icon::Run, true, 0.) {
                choice = Some(Choice::Submit(Action::Start));
            }
            if entry["id"].is_string() {
                if buttons("Save snapshot", 142., Icon::Add, false, 108.) {
                    choice = Some(Choice::Begin(Action::Snapshot));
                }
                if buttons("Related snapshots", 166., Icon::Clock, false, 258.) {
                    choice = Some(Choice::Related);
                }
            }
        }
        Kind::Snapshot => {
            if buttons("Start temporary copy", 197., Icon::Run, true, 0.) {
                choice = Some(Choice::Submit(Action::Start));
            }
            if buttons("Create copy", 130., Icon::Copy, false, 205.) {
                choice = Some(Choice::Begin(Action::Copy));
            }
            if buttons("Edit note", 100., Icon::None, false, 343.) {
                choice = Some(Choice::Begin(Action::Note));
            }
        }
        Kind::Profile => {
            if buttons("Configure new key", 178., Icon::Add, true, 0.) {
                choice = Some(Choice::Configure);
            }
            if buttons("Edit / export", 122., Icon::Settings, false, 186.) {
                choice = Some(Choice::Edit);
            }
            if buttons("Start temporary copy", 184., Icon::Run, false, 316.) {
                choice = Some(Choice::Submit(Action::Start));
            }
        }
    }
    if entry["id"].is_string() && entry["process"] != true {
        choice = more(ui, tail(bar, 90.), kind).or(choice);
    }
    choice
}

impl Browser {
    fn detail(
        &mut self,
        ui: &mut Ui,
        index: usize,
        prefs: Preferences,
        active: bool,
    ) -> Option<Choice> {
        let entry = &self.data[self.tab][index];
        let kind = self.kind();
        let mut choice = None;
        egui::Frame::new().inner_margin(16).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.;
            if entry["unavailable"] == true {
                ui.colored_label(
                    tone(ui, AMBER),
                    "Check the device directory and access permissions.",
                );
            }
            if entry["interrupted"] == true {
                ui.colored_label(
                    tone(ui, AMBER),
                    "Previous session interrupted. Check the key or restore a known snapshot.",
                );
            }
            if entry["reserved"] == true && entry["process"] != true {
                ui.weak("The key is in use. Waiting for the control endpoint.");
                ui.disable();
            }
            if active && let Some(f) = &mut self.form {
                ui.strong(if f.action == Action::Note {
                    "Edit note"
                } else {
                    f.action.label()
                });
                choice = f.show(ui, kind, entry, &self.data[0]);
                return;
            }
            let setup = if active { self.setup.as_ref() } else { None };
            preview(ui, &mut self.model, prefs, entry, setup, kind, &self.data);
            if kind == Kind::Snapshot {
                if let Some(note) = entry["description"].as_str().filter(|s| !s.is_empty()) {
                    ui.label(note);
                }
                ui.weak("Copies share the same USB identity. Use them one at a time.");
            }
            ui.add_space(4.);
            choice = actions(ui, kind, entry);
            if kind == Kind::Device
                && let Some(update) = profile_changes::find(&self.updates, entry)
            {
                profile_changes::show(ui, update);
            }
            ui.spacing_mut().item_spacing.y = 0.;
            metadata::raw(ui, "Technical details", entry);
        });
        choice
    }

    pub(super) fn entries(&mut self, ui: &mut Ui, prefs: Preferences) -> Option<Choice> {
        let kind = self.kind();
        if let Some(f) = &mut self.form
            && f.action == Action::Import
        {
            let mut choice = None;
            let title = if kind == Kind::Profile {
                "Import profile"
            } else {
                "Import archive"
            };
            sections::panel(ui, title, |ui, _| {
                choice = f.show(ui, kind, &Value::Null, &self.data[0]);
            });
            return choice;
        }
        let count = self.data[self.tab].as_array().map_or(0, Vec::len);
        let mut empty = true;
        let mut choice = None;
        for i in 0..count {
            let entry = &self.data[self.tab][i];
            if self
                .source
                .as_ref()
                .is_some_and(|id| entry["source_id"] != *id)
            {
                continue;
            }
            empty = false;
            let id = entry_id(entry).to_owned();
            let active = self.selected == id;
            let key = ui.id().with(("entry", self.tab, &id));
            let mut state = CollapsingState::load_with_default_open(ui.ctx(), key, false);
            state.set_open(active);
            let edge = tone(ui, LINE).lerp_to_gamma(
                tone(ui, BLUE),
                style::motion(ui, key.with("tint"), active) * 0.7,
            );
            let frame = egui::Frame::new()
                .fill(tone(ui, SIDE))
                .stroke(egui::Stroke::new(1_f32, edge))
                .corner_radius(10);
            let response = ui
                .push_id(key, |ui| {
                    frame.show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.;
                        let entry = &self.data[self.tab][i];
                        if heading(
                            ui,
                            kind,
                            entry,
                            active,
                            kind == Kind::Device
                                && profile_changes::find(&self.updates, entry).is_some(),
                        ) {
                            choice = Some(Choice::Toggle(id));
                        }
                        state.show_body_unindented(ui, |ui| {
                            let divider = band(ui, 1.);
                            line(ui, divider);
                            if !active {
                                ui.disable();
                            }
                            let action = self.detail(ui, i, prefs, active);
                            if active && action.is_some() {
                                choice = action;
                            }
                        });
                    })
                })
                .response;
            if self.reveal && active && state.openness(ui.ctx()) >= 1. {
                response.scroll_to_me(None);
                self.reveal = false;
            }
            ui.add_space(10.);
        }
        if empty {
            let text = if self.data.is_null() {
                "Loading library…"
            } else {
                match kind {
                    Kind::Device => {
                        "No devices yet. Turn off Temporary key when creating a key to keep it here."
                    }
                    Kind::Snapshot => {
                        "No snapshots yet. Expand a saved device and choose Save snapshot."
                    }
                    Kind::Profile => "No profiles yet. Choose New profile or import a TOML file.",
                }
            };
            let r = band(ui, 66.);
            ui.painter().rect_filled(r, 10, tone(ui, SIDE));
            icon(ui, r.left_center() + vec2(26., 0.), Icon::Folder, SUB);
            label(ui, rest(r, 48.), text, body(), SUB);
        }
        choice
    }
}
