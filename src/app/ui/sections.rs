// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Section {
    Settings,
    Events,
    Tests,
    Recordings,
    Library,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::Settings,
        Self::Events,
        Self::Tests,
        Self::Recordings,
        Self::Library,
    ];

    pub fn label(self) -> (&'static str, Icon) {
        match self {
            Self::Settings => ("Key settings", Icon::Settings),
            Self::Events => ("Events", Icon::List),
            Self::Tests => ("Tests", Icon::Test),
            Self::Recordings => ("Recordings", Icon::Folder),
            Self::Library => ("Library", Icon::Profiles),
        }
    }
}

pub(super) fn panel(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui, Rect)) {
    egui::Frame::new()
        .fill(tone(ui, SIDE))
        .stroke(egui::Stroke::new(1_f32, tone(ui, LINE)))
        .corner_radius(10)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            let head = band(ui, 32.);
            if !title.is_empty() {
                label(ui, head, title, strong(16.), INK);
            }
            ui.add_space(10.);
            body(ui, head);
        });
    ui.add_space(16.);
}

impl Desktop {
    pub(super) fn section(&self) -> Option<Section> {
        match &self.page {
            Page::Library => Some(Section::Library),
            Page::Recordings(_) => Some(Section::Recordings),
            Page::Key(p) if self.prefs.view == View::Workbench => match self.devices.get(p)?.tab {
                Tab::Settings => Some(Section::Settings),
                Tab::Events => Some(Section::Events),
                Tab::Tests => Some(Section::Tests),
                Tab::Workspace => None,
            },
            _ => None,
        }
    }

    pub(super) fn open_section(&mut self, section: Section) {
        if self.section() == Some(section) {
            return;
        }
        let tab = match section {
            Section::Settings => Tab::Settings,
            Section::Events => Tab::Events,
            Section::Tests => Tab::Tests,
            Section::Recordings => {
                self.page = Page::Recordings(Default::default());
                return;
            }
            Section::Library => {
                if matches!(self.page, Page::Key(_))
                    && let Some(id) = self.selected_id().map(str::to_owned)
                {
                    self.library.focus(id);
                }
                self.page = Page::Library;
                return;
            }
        };
        self.switch_view(View::Workbench);
        if let Page::Key(path) = &self.page
            && let Some(d) = self.devices.get_mut(path)
        {
            if tab == Tab::Events {
                d.inspector.reveal();
            }
            d.tab = tab;
        }
    }

    pub(super) fn show_section(&mut self, ui: &mut Ui, r: Rect, section: Section) {
        let r = inset(r, ((r.width() - 920.) / 2.).max(24.));
        let mut page = child(ui, ("section", section), r);
        let head = row(r, 18., 58.);
        let back = if self.running().is_some() {
            "Back to board"
        } else {
            "Back to Workbench"
        };
        let actions = row(head, 12., 34.);
        let back_button = tail(actions, 172.);
        let menu = cell(actions, actions.width() - back_button.width() - 44., 34.);
        let click = button(&mut page, back_button, back, Icon::ArrowLeft);
        let escape = self.shortcuts(ui.ctx())
            && ui.memory(|m| m.top_modal_layer().is_none())
            && shortcuts::LOCK.tapped(ui.ctx());
        let buttons = if section == Section::Events {
            menu
        } else {
            back_button
        };
        let text = cell(head, 0., buttons.left() - head.left() - 16.);
        label(ui, row(text, 0., 30.), section.label().0, strong(24.), INK);
        let sub = row(text, 34., 24.);
        let mut area = below(r, 92.);
        match section {
            Section::Library => {
                label(
                    ui,
                    sub,
                    "Manage saved devices, snapshots and profiles.",
                    body(),
                    SUB,
                );
            }
            Section::Recordings => {
                label(
                    ui,
                    sub,
                    "Open a recording in Timeline to replay its events.",
                    body(),
                    SUB,
                );
            }
            Section::Settings | Section::Events | Section::Tests => {
                let Page::Key(path) = &self.page else { return };
                let Some(d) = self.devices.get_mut(path) else {
                    return;
                };
                let name = label(
                    ui,
                    cell(sub, 0., sub.width() - 352.),
                    d.name(),
                    strong(14.),
                    INK,
                );
                workspace::connection(&page, d, rest(sub, name + 16.));
                if section == Section::Events {
                    workspace::actions(&mut page, d, menu, View::Workbench);
                }
                board::led_dialog(ui.ctx(), d, self.prefs.pico);
                if let Some(item) = d.confirm {
                    item.confirm(d, ui.ctx());
                }
                if d.state() == State::Waiting {
                    workspace::pending(&mut page, d, row(area, 0., 68.));
                    area = below(area, 76.);
                }
                let notices = workspace::notices(&mut page, d, area);
                if notices != area {
                    area = below(notices, 12.);
                }
            }
        }
        let mut body = child(&mut page, "body", area);
        let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        match section {
            Section::Events => {
                if let Page::Key(path) = &self.page
                    && let Some(d) = self.devices.get_mut(path)
                {
                    d.inspector.density(self.prefs.compact);
                    d.inspector.show(&mut body);
                }
            }
            Section::Settings => {
                scroll.show(&mut body, |ui| self.key_settings(ui));
            }
            Section::Tests => {
                if let Page::Key(path) = &self.page
                    && let Some(d) = self.devices.get_mut(path)
                {
                    scroll.show(&mut body, |ui| tests_tab::show(ui, d));
                }
            }
            Section::Recordings => {
                if let Page::Recordings(browser) = &mut self.page
                    && let Some(report) = scroll
                        .show(&mut body, |ui| browser.show(ui, &self.devices))
                        .inner
                {
                    self.open_report(report);
                }
            }
            Section::Library => {
                if let Some(p) = scroll.show(&mut body, |ui| self.library.show(ui)).inner {
                    self.select(p)
                } else if let Some(picker) = self.library.profiles.take() {
                    self.profiles = Some(picker);
                } else if let Some(draft) = self.library.draft.take()
                    && !self.draft.busy()
                {
                    self.draft = draft;
                    self.draft.persistent = self.prefs.keep;
                    self.page = Page::New;
                }
            }
        }
        if click.clicked() || escape {
            self.switch_view(View::Workbench);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
