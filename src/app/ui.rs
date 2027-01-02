// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

#[cfg(not(target_arch = "wasm32"))]
mod autosave;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
use browser::{Desktop, Device, session};
mod key;

// Desktop enforces MIN_WINDOW. Only a browser canvas can be phone-sized.
const COMPACT_WIDTH: f32 = if cfg!(target_arch = "wasm32") {
    920.
} else {
    0.
};
use key::Tab;
mod board;
mod board_only;
mod buttons;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
#[cfg(not(target_arch = "wasm32"))]
mod catalog;
#[cfg(not(target_arch = "wasm32"))]
mod closing;
mod composer;
#[cfg(not(target_arch = "wasm32"))]
mod connection;
#[cfg(not(target_arch = "wasm32"))]
mod dialogs;
mod diff;
#[cfg(not(target_arch = "wasm32"))]
mod editor;
#[cfg(not(target_arch = "wasm32"))]
mod features;
mod focus;
#[cfg(not(target_arch = "wasm32"))]
mod form;
#[cfg(not(target_arch = "wasm32"))]
mod hardware;
mod inspector;
#[cfg(not(target_arch = "wasm32"))]
mod lcd;
mod metadata;
mod motion;
#[cfg(not(target_arch = "wasm32"))]
mod offline;
mod preferences;
#[cfg(not(target_arch = "wasm32"))]
mod profile_changes;
#[cfg(not(target_arch = "wasm32"))]
mod profiles;
#[cfg(not(target_arch = "wasm32"))]
mod recordings;
#[cfg(not(target_arch = "wasm32"))]
mod sections;
#[cfg(not(target_arch = "wasm32"))]
mod session;
mod shell;
mod shortcuts;
#[cfg(not(target_arch = "wasm32"))]
mod sidebar;
mod style;
#[cfg(not(target_arch = "wasm32"))]
mod tests_tab;
mod theme;
mod workspace;

use super::*;
use eframe::egui;
use egui::{Rect, Ui, vec2};
use preferences::{Preferences, View};
#[cfg(not(target_arch = "wasm32"))]
use sections::Section;
#[cfg(not(target_arch = "wasm32"))]
use session::{Device, Job};
use state::State;
use std::collections::BTreeMap;
use style::*;

// egui subtracts one predicted frame. Polls need the full delay or they
// keep scheduling immediate repaints until the deadline actually arrives.
fn wake_after(ctx: &egui::Context, delay: Duration) {
    let frame = ctx.input(|i| Duration::from_secs_f32(i.predicted_dt));
    ctx.request_repaint_after(delay + frame);
}

#[cfg(not(target_arch = "wasm32"))]
const MIN_WINDOW: egui::Vec2 = vec2(940., 660.);

#[cfg(not(target_arch = "wasm32"))]
pub fn open(key: Option<NewKey>, path: Option<PathBuf>) -> Result<()> {
    #[cfg(any(target_os = "macos", windows))]
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("ui/assets/app.png"))?;
    #[cfg(not(any(target_os = "macos", windows)))]
    let icon = egui::IconData {
        rgba: include_bytes!("ui/assets/mark.rgba").to_vec(),
        width: 128,
        height: 128,
    };
    let options = eframe::NativeOptions {
        // Native Wayland leaves placement and stacking to the compositor.
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
                builder.with_x11();
            }
        })),
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1440., 900.])
            .with_min_inner_size(MIN_WINDOW),
        ..Default::default()
    };
    eframe::run_native(
        "RS-Key Emulator",
        options,
        Box::new(move |cc| {
            configure(&cc.egui_ctx);
            let resume = key.is_none() && path.is_none();
            let mut desk = Desktop::new(key, path);
            match library::root() {
                Ok(root) => {
                    if resume {
                        desk.resume = sidebar::previous(&root);
                    }
                    match Preferences::load(&root) {
                        Ok(p) => desk.prefs = p,
                        Err(e) => desk.notice = format!("Could not load desktop settings: {e}"),
                    }
                }
                Err(e) => desk.notice = e.to_string(),
            }
            desk.prefs.apply(&cc.egui_ctx);
            if resume {
                desk.draft = form::Draft::new_key(desk.prefs);
            }
            Ok(Box::new(desk))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn defaults() -> NewKey {
    match Cli::parse_from(["rsk-emu", "start"]).cmd {
        Some(Cmd::Start(k)) => k,
        _ => unreachable!(),
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn text(p: &Option<PathBuf>) -> String {
    p.as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}
#[cfg(not(target_arch = "wasm32"))]
fn path(s: &str) -> Option<PathBuf> {
    (!s.is_empty()).then(|| s.into())
}
#[cfg(not(target_arch = "wasm32"))]
fn field(s: &str) -> Option<String> {
    (!s.trim().is_empty()).then(|| s.trim().to_owned())
}
fn backend(s: &Value) -> &str {
    match s["backend"].as_str() {
        Some("native") => "Native",
        Some("picoem") => "Picoem",
        Some(other) => other,
        None => "Not reported",
    }
}
fn row(r: Rect, y: f32, h: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(0., y), vec2(r.width(), h.max(1.)))
}
fn tail(r: Rect, w: f32) -> Rect {
    cell(r, r.width() - w, w)
}
fn rest(r: Rect, x: f32) -> Rect {
    cell(r, x, r.width() - x)
}
fn below(r: Rect, y: f32) -> Rect {
    row(r, y, r.height() - y)
}
fn footer(r: Rect, h: f32) -> Rect {
    row(r, r.height() - h, h)
}
const TEMPORARY_HINT: &str = "Stopping this key deletes its credentials.";

fn temporary_switch(ui: &mut Ui, r: Rect, keep: &mut bool) {
    // desktop.toml stores the inverse preference as `keep`.
    let mut temporary = !*keep;
    switch(ui, r, "Temporary key", &mut temporary);
    *keep = !temporary;
}

fn badge(ui: &Ui, r: Rect, c: egui::Color32, name: &str) {
    ui.painter()
        .circle_filled(r.left_center() + vec2(3., 0.), 3., tone(ui, c));
    label(ui, rest(r, 12.), name, small(), c);
}
fn warning(ui: &mut Ui, r: Rect, message: &str) {
    fill(ui, r, ALERT);
    label(ui, inset(r, 16.), message, small(), AMBER);
    ui.interact(r, ui.next_auto_id(), egui::Sense::hover())
        .on_hover_text(message);
}

#[derive(Default)]
enum Page {
    #[default]
    Focus,
    Workbench,
    New,
    Library,
    #[cfg(not(target_arch = "wasm32"))]
    Recordings(Box<recordings::Browser>),
    #[cfg(target_arch = "wasm32")]
    Recordings,
    Key(PathBuf),
    Report,
}

impl Page {
    fn idle(view: View) -> Self {
        match view {
            View::Focus => Self::Focus,
            View::Workbench => Self::Workbench,
            View::Timeline => Self::Report,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Desktop {
    page: Page,
    prefs: Preferences,
    motion: motion::Motion,
    theme: theme::Reveal,
    expanded: Option<board_only::Window>,
    closing: closing::Exit,
    save_after: Option<Instant>,
    help: shortcuts::Help,
    settings: Option<Preferences>,
    notice: String,
    logo: Option<egui::TextureHandle>,
    library: catalog::Browser,
    profiles: Option<profiles::Picker>,
    devices: BTreeMap<PathBuf, Device>,
    last: Option<PathBuf>,
    draft: form::Draft,
    preview: Option<board::Kind>,
    board_preview: board::Preview,
    opening: Option<dialogs::Recording>,
    report: Option<inspector::Inspector>,
    doctor: Value,
    connection: connection::Connection,
    checking: Option<Job<Value>>,
    scan: Option<Job<sidebar::Discovery>>,
    saved: Value,
    resume: Option<String>,
    startup: Option<Instant>,
    scan_error: String,
    next: Option<Instant>,
}
#[cfg(not(target_arch = "wasm32"))]
impl Desktop {
    fn new(key: Option<NewKey>, initial: Option<PathBuf>) -> Self {
        let create = key.is_some();
        let mut key = key.unwrap_or_else(defaults);
        let selected = key.device.take();
        let mut desk = Self {
            startup: (!create && initial.is_none())
                .then(|| Instant::now() + Duration::from_millis(250)),
            draft: form::Draft::from(key),
            ..Default::default()
        };
        if let Some(id) = selected {
            desk.page = Page::Library;
            desk.library.focus(id);
        } else if create {
            desk.page = Page::New;
        }
        if let Some(p) = initial {
            desk.select(p)
        }
        desk
    }
    fn select(&mut self, path: PathBuf) {
        let section = self.section().is_some();
        if let Page::Key(old) = &self.page
            && let Some(d) = self.devices.get_mut(old)
        {
            d.contact = None;
            d.board.lock();
            d.capture.pause();
            d.confirm = None;
        }
        if !self.current(&path)
            && let Some(d) = self.devices.get_mut(&path)
        {
            d.reobserve();
        }
        let device = self
            .devices
            .entry(path.clone())
            .or_insert_with(|| Device::new(path.clone()));
        if section {
            self.prefs.view = View::Workbench;
        }
        if section || matches!(device.tab, Tab::Settings | Tab::Tests) {
            device.tab = Tab::Workspace;
        }
        self.last = Some(path.clone());
        self.page = Page::Key(path);
    }
    fn open_report(&mut self, mut report: inspector::Inspector) {
        // Both button models use the same firmware board ID.
        report.pico = self
            .devices
            .values()
            .find(|key| key.status["session"] == report.session)
            .and_then(|key| key.board.pico)
            .unwrap_or(self.prefs.pico);
        self.report = Some(report);
        self.page = Page::Report;
    }
    fn current(&self, path: &Path) -> bool {
        matches!(&self.page,Page::Key(p) if p==path)
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        if let Some(result) = Job::take(&mut self.scan) {
            match result {
                Err(e) => self.scan_error = e.to_string(),
                Ok(sidebar::Discovery {
                    paths,
                    saved,
                    updates,
                }) => {
                    self.scan_error.clear();
                    match saved {
                        Ok(rows) => self.update_saved(rows),
                        Err(error) => self.scan_error = error.to_string(),
                    }
                    match updates {
                        Ok(data) => self.library.updates = data,
                        Err(error) => {
                            self.library.updates.clear();
                            self.scan_error = format!("Cannot compare profiles: {error}");
                        }
                    }
                    for d in self.devices.values_mut() {
                        d.present = false;
                    }
                    for p in paths {
                        self.devices
                            .entry(p.clone())
                            .or_insert_with(|| Device::new(p))
                            .present = true;
                    }
                }
            }
        }
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        let discover = !minimized && !self.closing.active();
        if discover && self.scan.is_none() && self.next.is_none_or(|t| t <= Instant::now()) {
            self.scan = Some(Job::spawn(ctx, sidebar::discover));
            let interval = Duration::from_secs(1);
            self.next = Some(Instant::now() + interval);
        }
        if let Some(t) = self.next.filter(|_| discover) {
            wake_after(ctx, t.saturating_duration_since(Instant::now()));
        }
        if let Some(check) = Job::take(&mut self.checking) {
            self.doctor = check.unwrap_or_else(|e| json!({"diagnosis":e.to_string()}));
        }
        if self.checking.is_none() && self.doctor.is_null() {
            self.checking = Some(Job::spawn(ctx, || Ok(host::doctor())));
        }
        for (path, d) in &mut self.devices {
            let active = matches!(&self.page,Page::Key(p) if p==path);
            if !active
                || !ctx.input(|i| i.focused)
                || self.profiles.is_some()
                || self.settings.is_some()
                || self.connection.open
                || self.opening.is_some()
            {
                d.contact = None;
                d.confirm = None;
            }
            if !active {
                d.board.lock();
                d.capture.pause();
            }
            if active && self.prefs.view == View::Focus {
                d.tab = Tab::Workspace;
            }
            d.update(ctx, active);
            if let Some(directory) = d.finished.take()
                && active
                && self.opening.is_none()
                && !d.board.only
            {
                self.opening = Some(dialogs::Recording::from_path(ctx, directory));
            }
            if d.board.only && (!d.active() || d.tab != Tab::Workspace) {
                d.contact = None;
                d.board.lock();
            }
        }
        if self.sync_running() {
            ctx.request_repaint();
        }
        if let Some(until) = self.startup {
            if matches!(self.page, Page::Focus) {
                wake_after(ctx, until.saturating_duration_since(Instant::now()));
            } else {
                self.startup = None;
            }
        }
        if let Some(p) = self.draft.poll() {
            if matches!(self.page, Page::New) {
                self.select(p.clone());
                if let Some(view) = self.prefs.start {
                    self.prefs.view = view;
                }
            }
            let d = self
                .devices
                .entry(p.clone())
                .or_insert_with(|| Device::new(p));
            d.board.pico = self.draft.pico;
        }
        if let Some(id) = self.draft.created.take()
            && matches!(self.page, Page::New)
        {
            self.library.focus(id);
            self.page = Page::Library;
        }
        if (!matches!(self.page, Page::Report) || self.opening.is_some())
            && let Some(view) = &mut self.report
        {
            view.pause();
        }
        self.settings(ctx);
        self.connection.show(ctx, &mut self.doctor);
        if let Some(dialog) = self.opening.as_mut() {
            if let Some(report) = dialog.show(ctx) {
                self.open_report(report);
                self.opening = None;
            } else if dialog.closed {
                self.opening = None;
            }
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui, r, SIDE);
        let actions = inset(r, 12.);
        let head = row(actions, 12., 34.);
        icon(ui, head.left_center() + vec2(16., 0.), Icon::Mark, BLUE);
        label(ui, rest(head, 36.), "Virtual keys", mono(), BLUE);
        if tool(ui, tail(head, 32.), "Create virtual key", Icon::Add).clicked() {
            self.page = Page::New;
        }
        let mut list = child(ui, "keys", row(r, 56., r.height() - 166.));
        self.sidebar_navigation(&mut list);
        let usb = inset(footer(r, 106.), 14.);
        line(ui, row(r, 0., r.height() - 106.));
        if let Some(key) = self.last.as_ref().and_then(|path| self.devices.get(path)) {
            icon(
                ui,
                usb.left_top() + vec2(8., 23.),
                shell::engine(&key.status),
                SUB,
            );
            label(
                ui,
                rest(row(usb, 10., 26.), 24.),
                format!("{} backend", backend(&key.status)),
                body(),
                INK,
            );
            let (name, color) = if key.active() && key.status["fault"] != true {
                ("Worker running", GOOD)
            } else {
                key.state().caption()
            };
            badge(ui, rest(row(usb, 33., 22.), 24.), color, name);
        } else {
            label(ui, row(usb, 14., 34.), "Host connection", body(), INK);
        }
        let a = row(usb, 62., 30.);
        icon(ui, a.left_center() + vec2(8., 0.), Icon::Usb, BLUE);
        label(ui, rest(a, 24.), "USB/IP diagnostics", small(), BLUE);
        let check = click(ui, a, "usb", "USB/IP diagnostics");
        if check.has_focus() {
            outline(ui, a, BLUE);
        }
        if check.clicked() {
            self.check_usb(ui.ctx());
        }
        vertical(ui, r);
    }
    fn show(&mut self, ui: &mut Ui) {
        self.closing
            .request(ui.ctx(), &self.devices, self.scan.is_some());
        if self.closing.active() {
            ui.disable();
            for device in self.devices.values_mut() {
                device.contact = None;
            }
        }
        self.workspace(ui);
        self.closing.show(ui.ctx());
    }

    fn workspace(&mut self, ui: &mut Ui) {
        if self.board_only(ui) {
            return;
        }
        let content = self.shell(ui);
        self.content(ui, content);
        if !matches!(self.page, Page::Library) {
            self.library.cancel();
        }
        self.profile_picker(ui.ctx());
    }
    fn content(&mut self, ui: &mut Ui, content: Rect) {
        if matches!(self.page, Page::Key(_)) && self.prefs.view == View::Focus {
            self.focus_keys(ui, content);
        }
        match &self.page {
            Page::Focus if self.startup.is_some() => {
                board::dots(ui, content, self.prefs.grid);
            }
            Page::Focus => self.empty_focus(ui, content),
            Page::Workbench => self.empty_workbench(ui, content),
            Page::Library => self.show_section(ui, content, Section::Library),
            Page::Recordings(_) => self.show_section(ui, content, Section::Recordings),
            Page::New => {
                if let Some(key) = self
                    .last
                    .as_ref()
                    .and_then(|path| self.devices.get_mut(path))
                {
                    let mut back = child(ui, "background", content);
                    back.disable();
                    let mut prefs = self.prefs;
                    prefs.view = View::Focus;
                    let previous = key.tab;
                    focus::show(&mut back, key, content, prefs, false, None);
                    key.tab = previous;
                } else {
                    let mut back = child(ui, "background", content);
                    back.disable();
                    self.empty_focus(&mut back, content);
                }
                ui.painter().rect_filled(
                    content,
                    0,
                    egui::Color32::from_rgba_unmultiplied(11, 15, 21, 112),
                );
                if self.draft.show(ui, content, &self.doctor, self.prefs.pico) {
                    if let Some(d) = self.running() {
                        self.select(d.path.clone());
                    } else {
                        self.draft = form::Draft::new_key(self.prefs);
                        self.page = Page::Focus;
                    }
                } else if let Some(kind) = self.draft.browse.take() {
                    if kind == library::Kind::Profile {
                        self.profiles = Some(profiles::Picker::list(ui.ctx()));
                    } else {
                        self.library.browse(kind);
                        self.page = Page::Library;
                    }
                }
            }
            Page::Key(p) => {
                if let Some(section) = self.section() {
                    self.show_section(ui, content, section);
                    return;
                }
                let shortcuts = self.shortcuts(ui.ctx());
                if let Some(key) = self.devices.get_mut(p) {
                    key.inspector.density(self.prefs.compact);
                    let mut area = child(ui, (p, key.status["session"].as_str()), content);
                    let switch_hint = format!("{} · Switch key", key.name());
                    let heading;
                    if self.prefs.view == View::Timeline {
                        let (title, live) =
                            capture::timeline(&mut area, key, self.prefs, &mut self.opening);
                        heading = title;
                        if live {
                            self.switch_view(View::Focus);
                        }
                    } else {
                        let update = profile_changes::find(&self.library.updates, &key.status);
                        let (switch, title) =
                            workspace::show(&mut area, key, content, self.prefs, shortcuts, update);
                        heading = title;
                        if switch {
                            let tab = key.tab;
                            self.switch_view(View::Workbench);
                            if let Some(d) =
                                self.last.as_ref().and_then(|p| self.devices.get_mut(p))
                            {
                                d.tab = tab;
                            }
                        }
                    }
                    let pick = click(ui, heading, "switch-device", "Switch key")
                        .on_hover_text(switch_hint);
                    if pick.has_focus() {
                        outline(ui, heading, BLUE);
                    }
                    egui::Popup::menu(&pick).show(|ui| {
                        ui.set_width(245.);
                        egui::ScrollArea::vertical()
                            .max_height(380.)
                            .show(ui, |ui| {
                                ui.set_width(245.);
                                self.key_list(ui);
                            });
                    });
                }
            }
            Page::Report => self.recording(ui, content),
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl eframe::App for Desktop {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.save_after.is_some() {
            self.save_settings();
        }
        self.connection.shutdown();
        if let Some(id) = self.selected_id()
            && let Err(e) = library::root().and_then(|root| sidebar::remember(&root, id))
        {
            eprintln!("rsk-emu: could not remember selected device: {e}");
        }
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.motion.update(ctx, self.prefs);
        self.theme.frame(ctx, self.prefs);
        let previous = self.prefs;
        self.refresh(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| self.show(ui));
        self.request_frame(ctx);
        self.persist_settings(ctx, previous);
    }
}
