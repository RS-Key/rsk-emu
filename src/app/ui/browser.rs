// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Translate the worker's status and input into the desktop's device model.
use super::*;
use wasm_bindgen::prelude::*;

pub(super) mod catalog;
pub(super) mod form;
mod mobile;

// The draft and Timeline filter are on separate pages.
fn text_field_slot() -> egui::Id {
    egui::Id::new("web-text-field")
}

pub(super) fn text_field(response: &egui::Response) {
    if response.enabled() {
        response
            .ctx
            .data_mut(|data| data.insert_temp(text_field_slot(), response.id));
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = rskCommand)]
    fn dispatch(command: &str);
}
fn send(command: Value) {
    dispatch(&command.to_string());
}

#[wasm_bindgen]
pub struct Browser(eframe::WebRunner);

#[wasm_bindgen]
impl Browser {
    pub async fn start(
        canvas: web_sys::HtmlCanvasElement,
        settings: &str,
    ) -> Result<Browser, JsValue> {
        let runner = eframe::WebRunner::new();
        let prefs: Preferences = serde_json::from_str(settings).unwrap_or_default();
        runner
            .start(
                canvas,
                Default::default(),
                Box::new(move |cc| {
                    configure(&cc.egui_ctx);
                    prefs.apply(&cc.egui_ctx);
                    Ok(Box::new(Desktop {
                        ctx: cc.egui_ctx.clone(),
                        prefs,
                        draft: form::Draft::new_key(prefs),
                        ..Default::default()
                    }))
                }),
            )
            .await?;
        Ok(Self(runner))
    }
    // WebRunner applies the egui focus change on the next animation frame.
    pub fn focus_input_at(&self, x: f32, y: f32) -> bool {
        let Some(app) = self.0.app_mut::<Desktop>() else {
            return false;
        };
        let ctx = &app.ctx;
        let pos = egui::pos2(x, y) / ctx.zoom_factor();
        let id = ctx.data(|data| data.get_temp::<egui::Id>(text_field_slot()));
        let Some(field) = id.and_then(|id| ctx.read_response(id)) else {
            return false;
        };
        if !field.interact_rect.contains(pos) || ctx.layer_id_at(pos) != Some(field.layer_id) {
            return false;
        }
        field.request_focus();
        ctx.request_repaint();
        true
    }
    pub fn update(&self, data: &str) -> Result<(), String> {
        let mut app = self.0.app_mut::<Desktop>().ok_or("desktop unavailable")?;
        let data: Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
        if let Some(keys) = data.get("keys") {
            app.saved = keys.clone();
        }
        if let Some(msg) = data["message"].as_str() {
            app.notice = msg.to_owned();
        }
        if let Some(image) = data["image"].as_str() {
            app.draft.image = image.into();
        }
        if data["stopped"] == true {
            app.devices.clear();
            app.last = None;
            app.page = Page::Focus;
        }
        let status = &data["status"];
        if let Some(name) = status["name"].as_str() {
            let path = PathBuf::from(name);
            if data["opened"] == true {
                let mut d = Device {
                    path: path.clone(),
                    present: true,
                    inspector: inspector::Inspector::live(status),
                    ..Default::default()
                };
                d.board.pico = status["pico"].as_bool();
                app.devices.clear();
                app.devices.insert(path.clone(), d);
                app.select(path.clone());
                app.prefs.view = app.prefs.start.unwrap_or(app.prefs.view);
                app.draft = form::Draft::new_key(app.prefs);
                app.notice.clear();
            }
            if let Some(d) = app.devices.get_mut(&path) {
                d.status = status.clone();
                d.prompt = data["prompt"].clone();
                if let Some(row) = data.get("event") {
                    d.inspector
                        .append(std::slice::from_ref(row))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        if let Some(id) = status["device_id"].as_str()
            && let Some(saved) = app
                .saved
                .as_array_mut()
                .and_then(|rows| rows.iter_mut().find(|row| row["id"] == id))
        {
            *saved = status.clone();
            saved["id"] = json!(id);
        }
        app.ctx.request_repaint();
        Ok(())
    }
    pub fn frame(&self, rgba: &[u8]) {
        let Some(mut app) = self.0.app_mut::<Desktop>() else {
            return;
        };
        let size = [crate::screen_width(), crate::screen_height()];
        if rgba.len() != size[0] * size[1] * 4 {
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba);
        let ctx = app.ctx.clone();
        let Some(d) = app.devices.values_mut().next() else {
            return;
        };
        d.started = true;
        if let Some(texture) = &mut d.screen {
            texture.set(image.clone(), egui::TextureOptions::LINEAR);
        } else {
            d.screen = Some(ctx.load_texture("lcd", image.clone(), egui::TextureOptions::LINEAR));
        }
        d.image = Some(image);
        d.board.changed();
        ctx.request_repaint();
    }
}

pub(super) mod session {
    use super::*;
    pub(in super::super) use status::enabled;
    pub(in super::super) struct Contact {
        pub start: Instant,
        point: [u32; 2],
    }
    #[derive(Default)]
    pub(in super::super) struct Device {
        pub path: PathBuf,
        pub present: bool,
        pub inspector: inspector::Inspector,
        pub tab: Tab,
        pub confirm: Option<workspace::Destructive>,
        pub settings: bool,
        pub message: String,
        pub board: board::Board,
        pub status: Value,
        pub prompt: Value,
        pub screen: Option<egui::TextureHandle>,
        pub image: Option<egui::ColorImage>,
        pub contact: Option<Contact>,
        pub activity: Option<&'static str>,
        pub fault: Option<String>,
        pub started: bool,
    }
    impl Device {
        pub fn state(&self) -> State {
            State::from_status(&self.status)
        }
        pub fn active(&self) -> bool {
            self.status["process"] == true
        }
        pub fn name(&self) -> &str {
            self.status["name"].as_str().unwrap_or("Key")
        }
        pub fn frame(&self) -> Option<&egui::ColorImage> {
            self.image.as_ref()
        }
        pub fn drag(&mut self, point: [u32; 2]) {
            if let Some(contact) = &mut self.contact
                && contact.point != point
            {
                contact.point = point;
                let [x, y] = point;
                send(json!({"action":"press","x":x,"y":y}));
            }
        }

        pub fn can(&self, action: &str) -> bool {
            enabled(&self.status, action)
                && (!matches!(action, "press" | "touch" | "deny")
                    || self.board.accepts_input() && !self.settings)
        }
        pub fn send(&mut self, _: &egui::Context, _: &str, mut command: Value) {
            command["request"] = self.prompt["request"].clone();
            send(command);
        }
        pub fn touch(&mut self, _: &egui::Context, point: Option<[u32; 2]>) {
            if let Some([x, y]) = point.filter(|_| self.can("press")) {
                self.contact = Some(Contact {
                    start: Instant::now(),
                    point: [x, y],
                });
                send(json!({"action":"press","x":x,"y":y}));
            }
        }
    }
}

impl Desktop {
    pub(super) fn demo_label(&self) -> &'static str {
        if self.running().is_some_and(|d| d.status["demo"] == true) {
            "Cancel"
        } else {
            "Demo"
        }
    }
    pub(super) fn demo(&mut self) {
        if self.running().is_some() {
            self.switch_view(View::Focus);
        }
        send(json!({"action":"demo"}));
    }
    pub(super) fn save_settings(&mut self) {
        send(json!({"action":"settings","prefs":self.prefs}));
    }
    pub(super) fn begin_frame(&self, ctx: &egui::Context) -> bool {
        ctx.data_mut(|data| data.remove::<egui::Id>(text_field_slot()));
        self.devices.values().any(|d| d.contact.is_some())
            || ctx.input(|i| i.pointer.primary_pressed())
    }
    pub(super) fn finish_frame(&mut self, pressed: bool) {
        if let Some(d) = self.devices.values_mut().next() {
            if !matches!(self.page, Page::Key(_)) || self.prefs.view == View::Timeline {
                d.contact = None;
            }
            if pressed && d.status["panel"] == true && d.contact.is_none() {
                send(json!({"action":"release"}));
            }
        }
        self.settings(&self.ctx.clone());
    }
}
