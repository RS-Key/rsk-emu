// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! The UI runs on the window thread. Each key runs in its own worker.
use super::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

pub(super) mod session {
    pub(in super::super) use super::super::key::enabled;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = sendToBoard)]
    fn send_to_board(id: u32, action: &str);
}

mod library;
use library::{Firmware, Profile};
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Event {
    Catalog {
        items: Vec<Profile>,
    },
    Ready,
    Opened {
        name: String,
    },
    State {
        state: Status,
        reason: String,
        bcd: Option<u16>,
    },
    Submitted {
        id: u32,
        apdu: bool,
        length: usize,
    },
    Response {
        id: u32,
        data: Option<Vec<u8>>,
        message: Option<String>,
    },
    Frame,
    Crashed {
        message: String,
    },
    Failed {
        message: String,
    },
    Refused {
        message: String,
    },
    Unsaved {
        message: String,
    },
    Taken,
    Stopped,
}

#[derive(Deserialize, PartialEq, Copy, Clone)]
enum Status {
    Starting,
    Ready,
    Asking,
    Offline,
    Bootloader,
    Dead,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Action<'a> {
    Start {
        name: &'a str,
        board: &'a str,
        keep: bool,
        source: Firmware,
        r#ref: &'a str,
        update: bool,
    },
    Preferences {
        settings: String,
    },
    Press {
        x: u32,
        y: u32,
    },
    Exchange {
        id: u32,
        apdu: bool,
        data: &'a [u8],
    },
    Cancel {
        id: u32,
    },
    Release,
    Button {
        duration: u64,
    },
    Power,
    Stop,
}
pub(super) fn exchange(device: u32, id: u32, apdu: bool, data: &[u8]) {
    dispatch(device, Action::Exchange { id, apdu, data });
}
pub(super) fn cancel(device: u32, id: u32) {
    dispatch(device, Action::Cancel { id });
}
fn dispatch(id: u32, action: Action<'_>) {
    if let Ok(msg) = serde_json::to_string(&action) {
        send_to_board(id, &msg)
    }
}

#[derive(Default)]
struct Inbox {
    events: std::collections::VecDeque<(u32, Event)>,
    frames: BTreeMap<u32, Vec<u8>>,
    wake: Option<egui::Context>,
}
thread_local! { static INBOX: RefCell<Inbox> = RefCell::default(); }

#[wasm_bindgen]
pub fn deliver(id: u32, event: &str, pixels: &[u8]) -> Result<(), JsValue> {
    let event: Event =
        serde_json::from_str(event).map_err(|e| JsValue::from_str(&e.to_string()))?;
    INBOX.with_borrow_mut(|q| {
        if let Event::Frame = event {
            if pixels.len() != panel::WIDTH * panel::HEIGHT * 4 {
                return Err(JsValue::from_str("Wrong frame size"));
            }
            q.frames.insert(id, pixels.to_vec());
        } else {
            q.events.push_back((id, event));
        }
        if let Some(ctx) = &q.wake {
            ctx.request_repaint();
        }
        Ok(())
    })
}

#[wasm_bindgen]
pub async fn mount(canvas: web_sys::HtmlCanvasElement, settings: String) -> Result<(), JsValue> {
    let runner = eframe::WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                let ctx = &cc.egui_ctx;
                configure(ctx);
                INBOX.with_borrow_mut(|inbox| inbox.wake = Some(ctx.clone()));
                let mut desk = Desktop::default();
                desk.prefs.light = web_sys::window()
                    .and_then(|w| {
                        w.match_media("(prefers-color-scheme: light)")
                            .ok()
                            .flatten()
                    })
                    .is_some_and(|query| query.matches());
                if let Ok(mut prefs) = serde_json::from_str::<Preferences>(&settings)
                    && (60..=160).contains(&prefs.zoom)
                    && (20..=10000).contains(&prefs.hold_ms)
                {
                    prefs.view = prefs.start.unwrap_or(prefs.view);
                    desk.prefs = prefs;
                }
                desk.keep = desk.prefs.keep;
                desk.prefs.apply(ctx);
                desk.start(
                    "default",
                    board::Kind::Display,
                    false,
                    Firmware::Builtin,
                    false,
                );
                Ok(Box::new(desk))
            }),
        )
        .await
}

pub(super) struct Contact {
    pub start: Instant,
    id: u32,
}
impl Drop for Contact {
    fn drop(&mut self) {
        dispatch(self.id, Action::Release)
    }
}

#[derive(Default)]
pub(super) struct Device {
    pub client: composer::Client,
    id: u32,
    pub path: PathBuf,
    pub status: Value,
    pub prompt: Value,
    pub tab: Tab,
    pub inspector: inspector::Inspector,
    capture: Option<inspector::Inspector>,
    finished: Vec<inspector::Inspector>,
    playback: Option<usize>,
    clock: Option<Instant>,
    exchange: Option<(u32, bool, u64, Instant)>,
    pub message: String,
    pub fault: Option<String>,
    pub screen: Option<egui::TextureHandle>,
    pub started: bool,
    image: Option<egui::ColorImage>,
    pub board: board::Board,
    pub contact: Option<Contact>,
    pub confirm: Option<workspace::Destructive>,
    pub activity: Option<&'static str>,
    last: Option<Status>,
    saved: bool,
}
impl Device {
    fn apply(&mut self, event: Event) {
        let title = match event {
            Event::Ready => "Worker ready",
            Event::Opened { name } => {
                self.status["build"]["source"] = json!(name);
                "Firmware loaded"
            }
            Event::Stopped => {
                self.status["process"] = json!(false);

                "Stopped"
            }
            Event::Submitted { id, apdu, length } => {
                let seq = self.inspector.cursor() + 1;
                self.exchange = Some((id, apdu, seq, Instant::now()));
                self.row(
                    "usb-request",
                    json!({"protocol":if apdu{"CCID"}else{"CTAPHID"},
                    "operation":if apdu{"APDU"}else{"CBOR"},"length":length,"masked":true}),
                );
                return;
            }
            Event::Response { id, data, message } => {
                if let Some((sent, apdu, seq, start)) = self.exchange
                    && id == sent
                {
                    self.exchange = None;
                    let code = data.as_deref().and_then(|bytes| match (apdu, bytes) {
                        (true, [.., h, l]) => Some(format!("{h:02X}{l:02X}")),
                        (false, [n, ..]) => Some(format!("0x{n:02X}")),
                        _ => None,
                    });
                    self.row("usb-response",json!({"protocol":if apdu{"CCID"}else{"CTAPHID"},
                        "operation":if apdu{"APDU"}else{"CBOR"},"request_seq":seq,"length":data.as_ref().map(Vec::len),
                        "status_code":code,"elapsed_us":start.elapsed().as_micros(),"masked":true}));
                }
                self.client.response(id, data, message);
                return;
            }
            Event::State { state, reason, bcd } => {
                self.client.identity(self.id, bcd);
                if self.last.replace(state) == Some(state) {
                    return;
                }
                let ready = matches!(state, Status::Ready | Status::Asking);
                self.status["ready"] = json!(ready);
                self.status["usb"] = json!(ready);
                self.status["waiting"] = json!(state == Status::Asking);
                self.status["bootloader"] = json!(state == Status::Bootloader);
                self.status["fault"] = json!(state == Status::Dead);
                if !reason.is_empty() {
                    self.message = reason
                }
                self.state().caption().0
            }
            Event::Refused { message } | Event::Unsaved { message } => {
                self.message = message;
                "Operation failed"
            }
            Event::Taken => {
                self.status["process"] = json!(false);
                self.fault =
                    Some("This key is open in another tab. Close it there and try again.".into());
                "Key busy"
            }
            Event::Crashed { message } | Event::Failed { message } => {
                self.fault = Some(message);
                self.status["process"] = json!(false);
                "Worker stopped"
            }
            Event::Frame | Event::Catalog { .. } => return,
        };
        if !self.active() {
            self.status["ready"] = json!(false);
            self.status["waiting"] = json!(false);
            self.status["usb"] = json!(false);
            self.contact = None;
            self.screen = None;
            self.image = None;
            self.board.lock();
        }
        self.event(title);
        if !self.active()
            && let Some(record) = self.capture.take()
        {
            self.finished.push(record);
        }
    }
    fn event(&mut self, title: &str) {
        self.row(title, json!({}));
    }
    fn row(&mut self, title: &str, fields: Value) {
        let start = *self.clock.get_or_insert_with(Instant::now);
        let mut row = json!({"event":title,"session":self.status["session"],"seq":self.inspector.cursor()+1,"ms":start.elapsed().as_millis(),
            "usb":self.status["usb"], "waiting":self.status["waiting"],"attachment":self.id});
        if let (Value::Object(target), Value::Object(extra)) = (&mut row, fields) {
            target.extend(extra);
        }
        if let Err(e) = self.inspector.append(std::slice::from_ref(&row)) {
            self.message = e.to_string();
        }
        if let Some(record) = &mut self.capture
            && let Err(e) = record.append_recorded(&[row])
        {
            self.message = e.to_string();
        }
    }
    fn frame(&mut self, ctx: &egui::Context, rgba: &[u8]) {
        let img = egui::ColorImage::from_rgba_unmultiplied([panel::WIDTH, panel::HEIGHT], rgba);
        if let Some(texture) = &mut self.screen {
            texture.set(img.clone(), egui::TextureOptions::LINEAR)
        } else {
            self.screen = Some(ctx.load_texture("LCD", img.clone(), egui::TextureOptions::LINEAR))
        }
        self.image = Some(img);
        self.started = true;
    }
    pub fn board_frame(&mut self) -> (&mut board::Board, Option<&egui::ColorImage>) {
        (&mut self.board, self.image.as_ref())
    }
    pub fn name(&self) -> &str {
        self.status["name"].as_str().unwrap_or("Key")
    }
    pub fn state(&self) -> State {
        State::from_status(&self.status)
    }
    pub fn active(&self) -> bool {
        self.status["process"] == true
    }
    pub fn temporary(&self) -> bool {
        !self.saved
    }
    pub fn recording(&self) -> bool {
        self.capture.is_some()
    }
    pub fn can(&self, name: &str) -> bool {
        self.active() && key::enabled(&self.status, name)
    }
    pub fn can_answer(&self, name: &str) -> bool {
        self.state() == State::Waiting
            && self.can(name)
            && (name != "deny" || self.client.pending())
    }
    pub fn touch(&mut self, _: &egui::Context, point: Option<[u32; 2]>) {
        if let Some([x, y]) = point {
            self.contact = Some(Contact {
                start: Instant::now(),
                id: self.id,
            });
            dispatch(self.id, Action::Press { x, y });
            self.event("input");
        }
    }
    pub fn send(&mut self, _: &egui::Context, _: &str, q: Value) {
        let Some(op) = q["action"].as_str().filter(|name| self.can(name)) else {
            return;
        };
        let action = match op {
            "button" | "touch" => Action::Button {
                duration: q["duration"].as_u64().unwrap_or(110),
            },
            "deny" if self.can_answer("deny") => {
                self.client.cancel("Denied on the virtual key");
                self.event("denied");
                return;
            }
            "stop" => Action::Stop,
            "power-cycle" => Action::Power,
            _ => return,
        };
        dispatch(self.id, action);
        self.event(op);
    }
    pub fn record_button(&mut self, ui: &mut Ui, r: Rect) {
        if button(
            ui,
            r,
            if self.recording() {
                "Stop recording"
            } else {
                "Record"
            },
            if self.recording() {
                Icon::Stop
            } else {
                Icon::Record
            },
        )
        .clicked()
        {
            if self.recording() {
                self.event("recording-stopped");
                if let Some(record) = self.capture.take() {
                    self.playback = Some(self.finished.len());
                    self.finished.push(record);
                }
                self.tab = Tab::Tests;
            } else {
                self.capture = Some(inspector::Inspector::live(&self.status));
                self.event("recording");
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Desktop {
    pub page: Page,
    pub prefs: Preferences,
    pub motion: motion::Motion,
    pub theme: theme::Reveal,
    pub help: shortcuts::Help,
    pub settings: Option<Preferences>,
    pub notice: String,
    pub logo: Option<egui::TextureHandle>,
    pub profiles: bool,
    pub devices: BTreeMap<PathBuf, Device>,
    pub last: Option<PathBuf>,
    next: u32,
    name: String,
    source: Firmware,
    reference: String,
    saved: Vec<Profile>,
    update: bool,
    kind: Option<board::Kind>,
    preview: board::Preview,
    keep: bool,
}

impl Desktop {
    fn start(&mut self, name: &str, kind: board::Kind, keep: bool, source: Firmware, update: bool) {
        let path = PathBuf::from(name);
        if let Some(d) = self.devices.get(&path)
            && d.active()
        {
            if d.temporary() && keep && source == Firmware::Resume {
                self.notice = "Stop the temporary key with this name first.".into();
                return;
            }
            self.notice = "This key is already running.".into();
            return;
        }
        let Some(id) = self.next.checked_add(1) else {
            self.notice = "Reload to start a new key.".into();
            return;
        };
        self.next = id;
        let display = kind == board::Kind::Display;
        let pico = kind == board::Kind::Pico;
        let variant = if display {
            "display"
        } else if pico {
            "token2-pico"
        } else {
            "default"
        };
        let mut d = Device {
            id,
            path: path.clone(),
            saved: keep,
            status: json!({"name":name,"session":id.to_string(),"backend":"picoem","transport":"Browser USB","process":true,"panel":display,"actions":["stop","power-cycle"],"build":{"source":"builtin","board":board::face(display,pico).1}}),
            ..Default::default()
        };
        if !display {
            d.status["actions"] = json!(["button", "touch", "deny", "stop", "power-cycle"])
        }
        d.board.pico = Some(pico);
        d.inspector = inspector::Inspector::live(&d.status);
        self.devices.insert(path.clone(), d);
        self.select(path);
        dispatch(
            id,
            Action::Start {
                name,
                board: variant,
                keep,
                source,
                r#ref: &self.reference,
                update,
            },
        );
        self.update = false;
        self.name.clear();
        self.source = Firmware::Builtin;
        self.reference.clear();
    }
    pub fn can_create(&self) -> bool {
        true
    }
    pub fn running(&self) -> Option<&Device> {
        self.last
            .as_ref()
            .and_then(|path| self.devices.get(path))
            .filter(|d| d.active())
    }
    pub fn current(&self, path: &Path) -> bool {
        matches!(&self.page,Page::Key(p) if p==path)
    }
    pub fn select(&mut self, path: PathBuf) {
        if let Some(old) = self.last.as_ref().and_then(|p| self.devices.get_mut(p)) {
            old.contact = None;
            old.confirm = None;
            old.board.lock();
        }
        self.last = Some(path.clone());
        self.page = Page::Key(path);
    }
    pub fn bindings_enabled(&self, ctx: &egui::Context) -> bool {
        self.prefs.shortcuts
            && !self.requests_open()
            && !self.help.active()
            && !self.profiles
            && self.settings.is_none()
            && !ctx.is_popup_open()
            && !egui::Popup::is_any_open(ctx)
            && ctx.input(|i| i.focused)
            && !self
                .devices
                .values()
                .any(|d| d.confirm.is_some() || d.board.modal())
    }
    pub fn key_list(&mut self, ui: &mut Ui) {
        let mut next = None;
        for (path, d) in &self.devices {
            if ui
                .selectable_label(
                    self.current(path),
                    format!("{}  ·  {}", d.name(), d.state().label()),
                )
                .clicked()
            {
                next = Some(path.clone());
                ui.close();
            }
        }
        if let Some(p) = next {
            self.select(p)
        }
    }
    pub fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        fill(ui, r, SIDE);
        let mut inner = child(ui, "keys", inset(below(r, 18.), 16.));
        inner.heading("Keys");
        inner.add_space(12.);
        self.key_list(&mut inner);
        inner.separator();
        let area = band(&mut inner, 34.);
        if button(&mut inner, area, "Library", Icon::Folder).clicked() {
            self.page = Page::Library;
        }
        let area = band(&mut inner, 34.);
        if button(&mut inner, area, "Recordings", Icon::Record).clicked() {
            self.page = Page::Recordings;
        }
    }
    fn drain(&mut self, ctx: &egui::Context) {
        let (events, frames) = INBOX
            .with_borrow_mut(|q| (std::mem::take(&mut q.events), std::mem::take(&mut q.frames)));
        for (id, event) in events {
            if id == 0 {
                match event {
                    Event::Catalog { items } => self.saved = items,
                    Event::Failed { message } => self.notice = message,
                    _ => {}
                }
                continue;
            }
            if let Some(d) = self.devices.values_mut().find(|d| d.id == id && d.active()) {
                d.apply(event)
            }
        }
        for (id, pixels) in frames {
            if let Some(d) = self.devices.values_mut().find(|d| d.id == id && d.active()) {
                d.frame(ctx, &pixels)
            }
        }
    }
    fn compact(&mut self, ui: &mut Ui, r: Rect, keys: bool) {
        self.focus_keys(ui, r);
        let Page::Key(ref path) = self.page else {
            return;
        };
        let Some(d) = self.devices.get_mut(path) else {
            return;
        };
        let top = inset(row(r, 8., 34.), 12.);
        if tool(ui, tail(top, 34.), "Key settings", Icon::Settings).clicked() {
            d.contact = None;
            d.board.lock();
            d.tab = if d.tab == Tab::Settings {
                Tab::Workspace
            } else {
                Tab::Settings
            };
        }
        let area = below(r, 50.);
        if d.tab == Tab::Settings {
            d.browser_settings(ui, area);
            return;
        }
        let mut content = child(ui, "compact-key", area);
        egui::ScrollArea::vertical()
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            )
            .show(&mut content, |ui| {
                let h = if self.prefs.view == View::Timeline {
                    0.
                } else {
                    (area.height() - 48.).clamp(394., 650.)
                };
                if h > 0. {
                    let stage = band(ui, h);
                    board::show(
                        ui,
                        d,
                        stage,
                        Preferences {
                            view: View::Focus,
                            ..self.prefs
                        },
                        keys,
                    );
                }
                let info = band(ui, 38.);
                workspace::connection(ui, d, inset(info, 10.));
                let header = band(ui, 44.);
                workspace::actions(ui, d, inset(header, 8.), self.prefs.view);
                let bounds = band(ui, 510.);
                let mut view = child(ui, "compact-activity", bounds);
                egui::ScrollArea::horizontal().show(&mut view, |ui| {
                    ui.set_min_width(900.);
                    if self.prefs.view == View::Timeline {
                        d.inspector.review(ui);
                    } else {
                        d.inspector.show(ui);
                    }
                });
            });
        if let Some(item) = d.confirm {
            item.confirm(d, ui.ctx())
        }
        board::led_dialog(ui.ctx(), d, self.prefs.pico);
    }
    fn show(&mut self, ui: &mut Ui) {
        if self.board_only(ui) {
            return;
        }
        let r = self.shell(ui);
        let keys = self.shortcuts(ui.ctx());
        match &self.page {
            Page::New => self.create(ui, r),
            Page::Library | Page::Recordings => self.library_page(ui, r),
            Page::Key(_) => {
                if r.width() < COMPACT_WIDTH && ui.max_rect().width() < COMPACT_WIDTH {
                    self.compact(ui, r, keys);
                    return;
                }
                if self.prefs.view == View::Focus {
                    self.focus_keys(ui, r)
                }
                let Page::Key(ref path) = self.page else {
                    return;
                };
                let Some(d) = self.devices.get_mut(path) else {
                    return;
                };
                if d.tab != Tab::Workspace || self.prefs.view == View::Timeline {
                    let mut area = child(ui, "events", inset(below(r, 24.), 24.));
                    if area.button("Back to key").clicked() {
                        d.tab = Tab::Workspace;
                        d.playback = None;
                        self.prefs.view = View::Focus;
                    }
                    if d.tab == Tab::Settings {
                        d.browser_settings(&mut area, below(r, 64.));
                    } else if d.tab == Tab::Tests
                        && let Some(insp) = d.playback.and_then(|n| d.finished.get_mut(n))
                    {
                        insp.review(&mut child(ui, "recording", below(r, 66.)));
                    } else if self.prefs.view == View::Timeline {
                        let insp = d.capture.as_mut().unwrap_or(&mut d.inspector);
                        insp.density(self.prefs.compact);
                        if let Some(view) = insp.review(&mut child(ui, "review", below(r, 66.))) {
                            insp.monitor(
                                ui,
                                view,
                                board::display_model(&d.status),
                                d.board.pico.unwrap_or(false),
                                d.screen.as_ref(),
                                self.prefs.grid,
                            );
                        }
                    } else {
                        d.inspector
                            .show(&mut child(ui, "events-panel", below(r, 64.)));
                    }
                } else {
                    workspace::show(ui, d, r, self.prefs, keys);
                }
            }
            _ => {
                let mut area = child(ui, "devices", inset(below(r, 20.), 20.));
                self.key_list(&mut area);
            }
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let before = self.prefs;
        self.drain(ctx);
        self.motion.update(ctx, self.prefs);
        self.theme.frame(ctx, self.prefs);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| self.show(ui));
        self.request_frame(ctx);
        self.settings(ctx);
        if before != self.prefs
            && let Ok(settings) = serde_json::to_string(&self.prefs)
        {
            dispatch(0, Action::Preferences { settings });
        }
        if self.profiles {
            let modal = dialog(ctx, "profiles").show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 70.).clamp(208., 560.));
                if modal_title(ui, "Profiles") {
                    self.profiles = false;
                }
                if self.library_rows(ui) {
                    self.profiles = false;
                }
            });
            if modal.should_close() {
                self.profiles = false;
            }
        }
    }
}
