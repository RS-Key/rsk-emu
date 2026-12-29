// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
#[cfg(test)]
use egui::Key;
use egui::{Color32, Pos2};

const NAV: f32 = 68.;
const FOOT: f32 = 36.;
const HELP_TRIGGER: &str = "shortcuts";

pub(super) fn engine(data: &Value) -> Icon {
    match data["backend"].as_str() {
        Some("picoem") => Icon::Chip,
        Some("native") => Icon::Window,
        _ => Icon::None,
    }
}

fn footer_width(ui: &Ui, text: &str, lead: f32) -> f32 {
    let width = ui
        .painter()
        .layout_no_wrap(text.into(), small(), INK)
        .size()
        .x;
    width.ceil() + lead + 2. * ui.spacing().button_padding.x
}

fn footer_label(ui: &Ui, rect: Rect, glyph: Icon, text: &str, color: Color32) {
    let content = inset(rect, ui.spacing().button_padding.x);
    icon(ui, content.left_center() + vec2(8., 0.), glyph, SUB);
    label(
        ui,
        rest(content, 16. + ui.spacing().item_spacing.x),
        text,
        small(),
        color,
    );
}

fn action(ui: &mut Ui, r: Rect, name: &str, glyph: Icon, active: bool) -> bool {
    let res = click(ui, r, name, name).on_disabled_hover_text("Start a key to use this view");
    let t = motion(ui, res.id, !active && (res.hovered() || res.has_focus()));
    if t > 0. && !active {
        ui.painter()
            .rect_filled(r, 7, tone(ui, HEAD).gamma_multiply(t));
    }
    if res.has_focus() {
        outline(ui, r, BLUE);
    }
    let width = ui
        .painter()
        .layout_no_wrap(name.into(), small(), INK)
        .size()
        .x;
    let x = ((r.width() - width - 22.) / 2.).max(1.);
    icon(
        ui,
        r.left_center() + vec2(x + 7., 0.),
        glyph,
        if active { BLUE } else { SUB },
    );
    label(
        ui,
        rest(r, x + 22.),
        name,
        small(),
        if active || res.hovered() { INK } else { SUB },
    );
    res.clicked()
}

pub(super) fn brand(ui: &Ui, r: Rect, logo: &mut Option<egui::TextureHandle>, compact: bool) {
    fill(ui, r, BG);
    line(ui, r);
    let y = r.center().y;
    let logo = logo.get_or_insert_with(|| {
        ui.ctx().load_texture(
            "RS-Key",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("assets/mark.rgba"),
            ),
            egui::TextureOptions::LINEAR,
        )
    });
    let (x, size) = if compact { (28., 40.) } else { (44., 42.) };
    ui.painter().image(
        logo.id(),
        Rect::from_center_size(egui::pos2(r.left() + x, y), vec2(size, size)),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
    if compact && r.width() < 300. {
        label(
            ui,
            cell(row(r, 4., 24.), 52., 84.),
            "RS-Key",
            strong(20.),
            INK,
        );
        label(
            ui,
            cell(row(r, 32., 18.), 52., 84.),
            "Emulator",
            small(),
            SUB,
        );
        return;
    }
    let name = if compact { 52. } else { 67. };
    label(ui, cell(r, name, 88.), "RS-Key", strong(22.), INK);
    if compact || r.width() > 1090. {
        label(
            ui,
            cell(r, name + 89., 120.),
            "/   Emulator",
            if compact {
                body()
            } else {
                egui::FontId::proportional(16.)
            },
            SUB,
        );
    }
}

impl Desktop {
    pub(super) fn switch_view(&mut self, view: View) {
        let Some(path) = self.running().map(|d| d.path.clone()) else {
            self.page = Page::idle(view);
            self.prefs.view = view;
            self.last = None;
            return;
        };
        self.last = Some(path.clone());
        let Some(d) = self.devices.get_mut(&path) else {
            return;
        };
        if view == View::Timeline {
            d.clear_frame();
        }
        if !matches!(self.page, Page::Key(_))
            || self.prefs.view == View::Timeline && view != View::Timeline
        {
            d.reobserve();
        }
        d.capture.pause();
        d.board.lock();
        d.confirm = None;
        d.contact = None;
        d.tab = Tab::Workspace;
        self.page = Page::Key(path);
        if view != self.prefs.view {
            self.prefs.view = view;
        }
    }

    fn header(&mut self, ui: &mut Ui, r: Rect) {
        brand(ui, r, &mut self.logo, false);
        let shortcuts = self.app_shortcuts(ui);
        let ctx = ui.ctx().clone();
        let keys = |binding: shortcuts::Binding| shortcuts && binding.tapped(&ctx);
        let strip = cell(
            row(r, 14., 40.),
            (r.width() / 2. - 170.).min(r.width() - 696.),
            340.,
        );
        ui.painter().rect_filled(strip, 10, tone(ui, SIDE));
        outline(ui, strip, LINE);
        let strip = strip.shrink2(vec2(0., 4.));
        let selected = match self.page {
            Page::Focus => Some(View::Focus),
            Page::Workbench | Page::Library | Page::Recordings(_) => Some(View::Workbench),
            Page::Key(_) => Some(self.prefs.view),
            Page::Report => Some(View::Timeline),
            _ => None,
        };
        let mut x = 4.;
        let buttons = shortcuts::VIEWS.map(|(view, hotkey, glyph, width)| {
            let rect = cell(strip, x, width);
            let active = Some(view) == selected;
            if active {
                motion::indicator(ui, strip, x, width);
            }
            x += width;
            (view, hotkey, glyph, rect, active)
        });
        for (view, hotkey, glyph, rect, active) in buttons {
            let name = hotkey.name;
            let mut item = child(ui, name, rect);
            if action(&mut item, rect, name, glyph, active) || keys(hotkey) {
                self.switch_view(view);
                ui.ctx().request_repaint();
            }
        }
        let tools = tail(
            inset(row(r, 16., 35.), if r.width() > 1100. { 30. } else { 16. }),
            310.,
        );
        if (action(ui, cell(tools, 0., 94.), "Profiles", Icon::Profiles, false)
            || keys(shortcuts::PROFILES))
            && !self.draft.busy()
        {
            self.profiles = Some(profiles::Picker::list(ui.ctx()));
        }
        if action(
            ui,
            cell(tools, 96., 96.),
            "Settings",
            Icon::Gear,
            self.settings.is_some(),
        ) || keys(shortcuts::SETTINGS)
        {
            self.settings = Some(self.prefs);
        }
        vertical(ui, cell(tools.shrink2(vec2(0., 8.)), 188., 1.));
        if button(ui, tail(tools, 102.), "New key", Icon::Add).clicked() || keys(shortcuts::NEW) {
            if matches!(self.page, Page::Focus)
                && let Some(kind) = self.preview
            {
                self.draft = form::Draft::for_board(self.prefs, kind);
            }
            self.page = Page::New;
        }
    }
    // Closing help returns focus to its button. Space and Enter still
    // activate that button, but application shortcuts remain available.
    fn app_shortcuts(&self, ui: &Ui) -> bool {
        self.bindings_enabled(ui.ctx())
            && (!ui.ctx().wants_keyboard_input()
                || ui.memory(|m| m.has_focus(ui.id().with(HELP_TRIGGER))))
    }
    pub(super) fn shortcuts(&self, ctx: &egui::Context) -> bool {
        !ctx.wants_keyboard_input() && self.bindings_enabled(ctx)
    }
    fn bindings_enabled(&self, ctx: &egui::Context) -> bool {
        self.prefs.shortcuts
            && !self.closing.active()
            && !self.help.active()
            && self.settings.is_none()
            && self.profiles.is_none()
            && !self.connection.open
            && self.opening.is_none()
            && !ctx.is_popup_open()
            && !egui::Popup::is_any_open(ctx)
            && ctx.input(|i| i.focused)
            && !self.draft.busy()
            && !self
                .devices
                .values()
                .any(|d| d.confirm.is_some() || d.board.modal())
    }
    fn footer(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui, r, BG);
        line(ui, row(r, 0., 1.));
        let gap = ui.spacing().item_spacing.x;
        let bar = inset(r, 16.).shrink2(vec2(0., (r.height() - ui.spacing().interact_size.y) / 2.));
        let lead = 16. + gap;
        let connected = self
            .devices
            .values()
            .filter(|d| d.active() && d.status["usb"] == true)
            .count();
        let waiting = self
            .devices
            .values()
            .filter(|d| d.state() == State::Waiting)
            .map(|d| d.path.clone())
            .collect::<Vec<_>>();
        let count = format!("{connected} connected");
        let keys = cell(bar, 0., footer_width(ui, &count, lead));
        let picker = click(ui, keys, "key-picker", &count);
        let hovered = picker.hovered() || picker.has_focus();
        footer_label(ui, keys, Icon::Key, &count, if hovered { INK } else { SUB });
        if picker.has_focus() {
            outline(ui, keys, BLUE);
        }
        style::menu(&picker).show(|ui| {
            ui.set_width(245.);
            egui::ScrollArea::vertical()
                .max_height(280.)
                .show(ui, |ui| {
                    ui.set_width(245.);
                    self.key_list(ui);
                });
            if ui.button("Library").clicked() {
                self.page = Page::Library;
                ui.close();
            }
            if ui.button("Open recording…").clicked() {
                self.open_section(Section::Recordings);
                ui.close();
            }
        });
        let name = format!("{} awaiting input", waiting.len());
        let pending = cell(bar, keys.width() + gap, footer_width(ui, &name, 12.));
        motion::changed(
            ui,
            ui.id().with("waiting-change"),
            pending,
            !waiting.is_empty(),
            AMBER,
        );
        if !waiting.is_empty() {
            let res = click(ui, pending, "waiting", &name);
            badge(
                ui,
                inset(pending, ui.spacing().button_padding.x),
                AMBER,
                &name,
            );
            if res.has_focus() {
                outline(ui, pending, BLUE);
            }
            if res.clicked() {
                let next = waiting
                    .iter()
                    .position(|p| self.current(p))
                    .map_or(0, |n| (n + 1) % waiting.len());
                self.select(waiting[next].clone());
            }
        }
        let name = if self.checking.is_some() {
            "Checking USB client…"
        } else if self.doctor["host"] == true {
            "USB client available"
        } else {
            "USB client unavailable"
        };
        let usb = cell(
            bar,
            pending.right() - bar.left() + gap,
            footer_width(ui, name, lead),
        );
        let res = click(ui, usb, "diagnostics", "USB/IP diagnostics");
        footer_label(
            ui,
            usb,
            Icon::Usb,
            name,
            if res.hovered() { BLUE } else { SUB },
        );
        if res.has_focus() {
            outline(ui, usb, BLUE);
        }
        if res.on_hover_text("Check USB client").clicked() {
            self.check_usb(ui.ctx());
        }
        let short = tail(bar, footer_width(ui, "Shortcuts", lead));
        let theme = cell(bar, bar.width() - short.width() - gap - 36., 36.);
        let res = click(ui, theme, "theme", "Switch theme");
        let light = !ui.visuals().dark_mode;
        motion::changed(ui, res.id, theme, light, BLUE);
        icon(
            ui,
            theme.center(),
            if light { Icon::Dark } else { Icon::Light },
            if res.hovered() { BLUE } else { SUB },
        );
        if res.has_focus() {
            outline(ui, theme, BLUE);
        }
        if res.clicked() || self.app_shortcuts(ui) && shortcuts::THEME.tapped(ui.ctx()) {
            self.prefs.light = !self.prefs.light;
            self.theme.switch(ui.ctx(), self.prefs, theme.center());
        }
        let about = cell(bar, 0., theme.left() - bar.left() - gap);
        style::right(
            ui,
            about,
            concat!("RS-Key  ·  ", env!("RSK_RELEASE_VERSION")),
            MUTED,
        );
        let res = click(ui, short, HELP_TRIGGER, "Shortcuts");
        footer_label(
            ui,
            short,
            Icon::Keyboard,
            "Shortcuts",
            if res.hovered() { BLUE } else { SUB },
        );
        if res.has_focus() {
            outline(ui, short, BLUE);
        }
        let open = self.app_shortcuts(ui) && shortcuts::HELP.tapped(ui.ctx());
        self.help.show(res, self.prefs.shortcuts, open);
    }

    pub(super) fn shell(&mut self, ui: &mut Ui) -> Rect {
        let r = ui.max_rect();
        self.header(ui, row(r, 0., NAV));
        self.footer(ui, footer(r, FOOT));
        let mut main = row(r, NAV, r.height() - NAV - FOOT);
        if !self.notice.is_empty() {
            warning(ui, row(main, 0., 30.), &self.notice);
            if button(ui, tail(row(main, 0., 30.), 80.), "Dismiss", Icon::Close).clicked() {
                self.notice.clear();
            }
            main = below(main, 30.);
        }
        if matches!(
            self.page,
            Page::Library | Page::Recordings(_) | Page::Workbench
        ) || matches!(self.page, Page::Key(_)) && self.prefs.view == View::Workbench
        {
            let width = (r.width() * 0.17).clamp(204., 276.).round();
            self.sidebar(ui, cell(main, 0., width));
            rest(main, width)
        } else {
            main
        }
    }
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod tests;
