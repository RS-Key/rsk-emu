// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

mod led;
mod model;

use super::*;
use egui::{Color32, Pos2, TextureHandle, Vec2};
use model::Model;

const FIT: f32 = 0.94;
pub(super) const PREVIEW_HINT: &str = "Drag to rotate  ·  Double-click to reset";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Display,
    One,
    Pico,
}

#[derive(Default, PartialEq, Eq)]
enum Rotation {
    #[default]
    Free,
    Rotating,
    Locked,
}

#[derive(Default)]
pub(super) struct Board {
    rotation: Rotation,
    pub only: bool,
    pub pico: Option<bool>,
    pub rear: bool,
    flat: Option<bool>,
    zoom: Option<u16>,
    pub angles: Vec2,
    pub pulse: Option<Instant>,
    render: Option<([usize; 2], TextureHandle)>,
    lights: led::Preview,
    panel: Option<Rect>,
    ripple: Option<(Instant, Pos2)>,
}
impl Board {
    pub fn lock(&mut self) {
        self.only = false;
        if self.rotating() {
            self.rotation = Rotation::Locked;
        }
        self.rear = false;
        self.render = None;
        self.lights.editing = None;
        self.angles = Vec2::ZERO;
        self.pulse = None;
        self.ripple = None;
    }
    pub fn changed(&mut self) {
        if let Some((dims, _)) = &mut self.render {
            *dims = [0, 0];
        }
    }
    pub fn rotating(&self) -> bool {
        self.rotation == Rotation::Rotating
    }
    pub fn rotate(&mut self) {
        let rear = self.rear;
        self.lock();
        self.rotation = Rotation::Rotating;
        if rear {
            self.angles.x = std::f32::consts::PI;
        }
    }
    pub fn edit_led(&mut self) {
        self.lock();
        self.lights.editing = Some(0);
    }
    pub fn modal(&self) -> bool {
        self.lights.editing.is_some()
    }
    pub fn accepts_input(&self) -> bool {
        !self.rotating() && !self.rear && !self.modal()
    }
}

fn picture(ui: &Ui, tex: &TextureHandle, rect: Rect) {
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
}

fn drag(ui: &mut Ui, board: &mut Board, height: f32) {
    let res = ui
        .interact(
            ui.clip_rect(),
            ui.id().with("orbit"),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Grab);
    if board.rotating() && res.double_clicked() {
        board.angles = Vec2::ZERO;
        board.changed();
    } else if res.dragged_by(egui::PointerButton::Primary) {
        let delta = res.drag_delta();
        if delta != Vec2::ZERO {
            if !board.rotating() {
                board.rotate();
            }
            let sensitivity = std::f32::consts::PI / (height * 0.55).max(145.);
            board.angles += vec2(delta.x, -delta.y) * sensitivity;
            board.changed();
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

fn orbit(ui: &Ui, board: &mut Board, model: &Model, r: Rect, frame: Option<&egui::ColorImage>) {
    let factor = ui
        .ctx()
        .pixels_per_point()
        .min(1152. / r.height().max(r.width()));
    let size = (r.size() * factor).round().max(Vec2::splat(1.));
    let dims = [size.x as usize, size.y as usize];
    if board.render.as_ref().is_none_or(|(s, _)| *s != dims) {
        let pixels = model.render(dims, board.angles, frame);
        if let Some((size, tex)) = &mut board.render {
            tex.set(pixels, egui::TextureOptions::LINEAR);
            *size = dims;
        } else {
            board.render = Some((
                dims,
                ui.ctx()
                    .load_texture("orbit", pixels, egui::TextureOptions::LINEAR),
            ));
        }
    }
    if let Some((_, tex)) = &board.render {
        picture(ui, tex, r);
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn screen_texture(
    ui: &Ui,
    view: panel::View,
    theme: rsk_ui::theme::Theme,
) -> TextureHandle {
    let id = egui::Id::new(("lcd template", view, theme));
    if let Some(texture) = ui.ctx().data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let tex = ui.ctx().load_texture(
        "lcd template",
        lcd::image(view.pixels(theme)),
        egui::TextureOptions::LINEAR,
    );
    ui.ctx().data_mut(|data| data.insert_temp(id, tex.clone()));
    tex
}

#[cfg(not(target_arch = "wasm32"))]
fn splash(ui: &Ui, r: Rect) {
    picture(
        ui,
        &screen_texture(ui, panel::View::Splash, rsk_ui::theme::Theme::Dark),
        r,
    );
}

#[cfg(target_arch = "wasm32")]
fn splash(ui: &Ui, r: Rect) {
    fill(ui, r, FIELD);
    label(ui, inset(r, 12.), "Starting display…", small(), SUB);
}

fn panel(ui: &mut Ui, d: &mut Device, image: Rect) {
    if d.board.panel.replace(image) != Some(image) {
        d.contact = None;
    }
    fill(ui, image, FIELD);
    let Some(tex) = d.screen.as_ref() else {
        d.contact = None;
        if d.active() && d.fault.is_none() {
            // A restored key can boot into either palette. Wait for its own splash.
            if !d.started && d.status["build"]["origin"] != "snapshot" {
                splash(ui, image);
            }
        } else {
            label(ui, inset(image, 12.), "Display unavailable", small(), SUB);
        }
        return;
    };
    picture(ui, tex, image);
    if d.fault.is_some() || !ui.input(|i| i.focused) || !ui.is_enabled() {
        d.contact = None;
        return;
    }
    let input = ui
        .interact(
            image.intersect(ui.clip_rect()),
            ui.id().with(("screen", workspace::input_id(d))),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let (pressed, released) =
        ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
    if pressed
        && (input.is_pointer_button_down_on() || input.clicked())
        && let Some(p) = input.interact_pointer_pos()
        && image.contains(p)
    {
        d.touch(ui.ctx(), Some(workspace::point(image, p)));
        if let Some(contact) = &d.contact
            && ui.style().animation_time > 0.
        {
            d.board.ripple = Some((contact.start, p));
        }
    }
    let outside = d.prompt["purpose"] == "hold"
        && input.interact_pointer_pos().is_some_and(|p| {
            let [x, y] = workspace::point(image, p);
            !rsk_ui::ALLOW_RECT.contains(rsk_ui::Point::new(x as u16, y as u16))
        });
    if released || outside || !input.is_pointer_button_down_on() || !ui.rect_contains_pointer(image)
    {
        d.contact = None;
    } else if !pressed {
        d.touch(ui.ctx(), None);
    }
    if let Some((at, center)) = d.board.ripple.take()
        && ui.style().animation_time > 0.
    {
        let t = at.elapsed().as_secs_f32() / 0.14;
        if t < 1. {
            ui.painter()
                .with_clip_rect(image.intersect(ui.clip_rect()))
                .circle(
                    center,
                    6. + 10. * t,
                    BLUE.gamma_multiply(0.13 * (1. - t)),
                    egui::Stroke::new(1.4_f32, BLUE.gamma_multiply(0.75 * (1. - t))),
                );
            d.board.ripple = Some((at, center));
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn led_dialog(ctx: &egui::Context, d: &mut Device, pico: bool) {
    if d.board.modal() {
        let name = d.name().to_owned();
        d.board
            .lights
            .edit(ctx, d.board.pico.unwrap_or(pico), &name);
    }
}
pub(super) fn button_points(r: Rect, pico: bool) -> (Pos2, Pos2, f32) {
    let model = Model::get(if pico { Kind::Pico } else { Kind::One });
    let point = |x, y| model.project(r, vec2(x, y));
    if pico {
        (point(-4.12, -11.66), point(-4.84, -7.25), 0.29)
    } else {
        (point(-4.63, -5.25), point(0., 1.98), 0.21)
    }
}
fn boot(ui: &mut Ui, d: &mut Device, r: Rect, pico: bool, keys: bool) {
    let (center, led, size) = button_points(r, pico);
    let rect = Rect::from_center_size(center, Vec2::splat((size * r.width()).max(24.)));
    ui.interact(rect, ui.id().with("boot-drag"), egui::Sense::drag());
    let waiting = d.status["waiting"] == true;
    if d.active() {
        let state = if waiting {
            rsk_led::STATUS_TOUCH
        } else if d.activity.is_some() {
            rsk_led::STATUS_PROCESSING
        } else if d.state() == State::Starting {
            rsk_led::STATUS_BOOT
        } else {
            rsk_led::STATUS_IDLE
        };
        d.board
            .lights
            .draw(ui, led, 0.035 * r.width(), usize::from(state), pico);
    }
    if let Some(at) = d.board.pulse.take()
        && ui.style().animation_time > 0.
    {
        let t = at.elapsed().as_secs_f32() / 0.28;
        if t < 1. {
            let strength = (std::f32::consts::PI * t).sin();
            let color = tone(ui, BLUE);
            ui.painter().circle(
                center,
                r.width() * size * (0.47 + 0.18 * t),
                color.gamma_multiply(0.35 * strength),
                egui::Stroke::new(2_f32, color.gamma_multiply(strength)),
            );
            d.board.pulse = Some(at);
            ui.ctx().request_repaint();
        }
    }
    let confirm = d.can_answer("touch");
    if !confirm && (waiting || !d.can("button")) {
        return;
    }
    let res = click(
        ui,
        rect,
        ("boot", workspace::input_id(d)),
        if confirm {
            "Confirm presence"
        } else {
            "Click BOOT"
        },
    );
    if confirm || res.hovered() || res.has_focus() {
        let color = tone(ui, if confirm { AMBER } else { BLUE });
        ui.painter().circle(
            center,
            rect.width() * 0.5,
            color.gamma_multiply(0.16),
            egui::Stroke::new(1.7_f32, color),
        );
    }
    let space = confirm
        && keys
        && shortcuts::CONFIRM.tapped(ui.ctx())
        && !ui.input(|i| i.key_down(shortcuts::ROTATE.key));
    if res
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        || space
    {
        if confirm {
            d.send(ui.ctx(), "Responding…", json!({"action":"touch"}));
        } else {
            d.send(
                ui.ctx(),
                "Sending gesture…",
                json!({"action":"button","gesture":"click"}),
            );
        }
    }
}

fn tools(ui: &mut Ui, d: &mut Device, r: Rect, prefs: Preferences, display: bool, keys: bool) {
    let rom = d.status["bootloader"] == true;
    let state = &mut d.board;
    let wide = r.width() >= 298.;
    let dock = Rect::from_center_size(
        r.center(),
        vec2(
            if rom {
                240.
            } else if wide {
                298.
            } else {
                263.
            },
            if prefs.view == View::Focus { 41. } else { 35. },
        ),
    );
    let boxed = display || prefs.view == View::Workbench;
    ui.painter()
        .rect_filled(dock, 9, tone(ui, if boxed { BG } else { SIDE }));
    if boxed {
        outline(ui, dock, BORDER);
    }
    let a = dock.shrink(4.);
    let zoom = state.zoom.unwrap_or(prefs.zoom);
    for (x, n, ic, v) in [
        (0., "Zoom out", Icon::Minus, zoom.saturating_sub(10)),
        (78., "Zoom in", Icon::Add, zoom + 10),
    ] {
        if tool(ui, cell(a, x, 28.), n, ic).clicked() {
            state.zoom = Some(v.clamp(60, 160));
        }
    }
    let level = cell(a, 28., 50.);
    let res = click(ui, level, "fit", "Fit board");
    ui.painter().text(
        level.center(),
        egui::Align2::CENTER_CENTER,
        format!("{zoom}%"),
        egui::FontId::monospace(12.),
        tone(ui, if res.hovered() { BLUE } else { SUB }),
    );
    if res.on_hover_text("Fit board").clicked() {
        state.zoom = Some(100);
    }
    vertical(ui, cell(a.shrink2(vec2(0., 6.)), 110., 1.));
    let rotate = control(
        ui,
        cell(a, 115., if wide { 88. } else { 74. }),
        if state.rotating() { "Lock" } else { "Rotate" },
        if state.rotating() {
            Icon::Lock
        } else {
            Icon::Refresh
        },
        egui::Color32::TRANSPARENT,
    );
    if rotate.clicked()
        || keys
            && (shortcuts::ROTATE.tapped(ui.ctx())
                || state.rotating() && shortcuts::LOCK.tapped(ui.ctx()))
    {
        if state.rotating() {
            state.lock();
        } else {
            state.rotate();
        }
        d.contact = None;
    }
    let menu = cell(a, if wide { 204. } else { 188. }, 24.);
    let opts = tool(ui, menu, "Board view", Icon::More);
    style::menu(&opts).show(|ui| {
        ui.set_min_width(188.);
        for (rear, name) in [(false, "Front"), (true, "Back")] {
            if ui
                .selectable_label(
                    !state.rotating()
                        && state.rear == rear
                        && (rom || !display || !state.flat.unwrap_or(prefs.flat)),
                    name,
                )
                .clicked()
            {
                state.lock();
                state.rear = rear;
                state.flat = Some(false);
                ui.close();
            }
        }
        if display {
            if !rom
                && ui
                    .selectable_label(
                        !state.rotating() && state.flat.unwrap_or(prefs.flat),
                        "Screen only",
                    )
                    .clicked()
            {
                state.lock();
                state.flat = Some(true);
                ui.close();
            }
        } else {
            ui.separator();
            for (pico, name) in [(false, "RP2350-One"), (true, "Token2 Pico")] {
                if ui
                    .selectable_label(state.pico.unwrap_or(prefs.pico) == pico, name)
                    .clicked()
                {
                    state.lock();
                    state.pico = Some(pico);
                    ui.close();
                }
            }
            if !rom && ui.button("Board LED…").clicked() {
                state.lock();
                state.lights.editing = Some(0);
                ui.close();
            }
        }
        ui.separator();
        let mut zoom = state.zoom.unwrap_or(prefs.zoom);
        if ui
            .add(
                egui::Slider::new(&mut zoom, 60..=160)
                    .step_by(10.)
                    .suffix("%"),
            )
            .changed()
        {
            state.zoom = Some(zoom);
        }
        if ui.button("Fit").clicked() {
            state.zoom = Some(100);
            ui.close();
        }
        d.contact = None;
    });
    if rom {
        return;
    }
    if !display
        && control(
            ui,
            tail(a, if wide { 61. } else { 42. }),
            "LED",
            if wide { Icon::Light } else { Icon::None },
            Color32::TRANSPARENT,
        )
        .on_hover_text("Board LED preview")
        .clicked()
    {
        state.lock();
        state.lights.editing = Some(0);
    }
    if display
        && tool(
            ui,
            tail(a, 40.),
            if state.flat.unwrap_or(prefs.flat) {
                "Show board"
            } else {
                "Screen only"
            },
            Icon::Expand,
        )
        .clicked()
    {
        state.lock();
        state.flat = Some(!state.flat.unwrap_or(prefs.flat));
        d.contact = None;
    }
}

pub(super) fn dots(ui: &Ui, r: Rect, grid: bool) {
    fill(ui, r, SIDE);
    if grid {
        let color = tone(ui, BORDER).gamma_multiply(0.82);
        for y in (10..r.height() as usize).step_by(20) {
            for x in (10..r.width() as usize).step_by(20) {
                ui.painter()
                    .circle_filled(r.min + vec2(x as f32, y as f32), 0.87, color);
            }
        }
    }
}

pub(super) const CHOICES: [(Kind, &str, &str); 3] = [
    (Kind::One, "RP2350-One", "BOOT button"),
    (Kind::Pico, "Token2 Pico", "BOOT button"),
    (Kind::Display, "Touch LCD 2.8″", "240 × 320"),
];

pub(super) fn face(display: bool, pico: bool) -> (Kind, &'static str) {
    if display {
        (Kind::Display, "RP2350-Touch-LCD-2.8")
    } else if pico {
        (Kind::Pico, "Token2 Pico")
    } else {
        (Kind::One, "RP2350-One")
    }
}
pub(super) fn miniature(
    ui: &Ui,
    r: Rect,
    display: bool,
    pico: bool,
    screen: Option<&TextureHandle>,
) -> Rect {
    let (kind, _) = face(display, pico);
    let tex = Model::get(kind).texture(ui.ctx(), false).board;
    let scale = (r.width() / tex.size_vec2().x).min(r.height() / tex.size_vec2().y);
    let object = Rect::from_center_size(r.center(), tex.size_vec2() * scale);
    picture(ui, &tex, object);
    if display {
        if let Some(frame) = screen {
            picture(ui, frame, panel_rect(object));
        } else {
            splash(ui, panel_rect(object));
        }
    }
    object
}

pub(super) fn display_model(s: &Value) -> bool {
    s["panel"] == true
        || (s["bootloader"] == true && s["build"]["board"].as_str().is_some_and(|b| b != "default"))
}

#[derive(Default)]
pub(super) struct Preview {
    kind: Option<Kind>,
    board: Board,
}

impl Preview {
    pub fn show(&mut self, ui: &mut Ui, area: Rect, kind: Kind) {
        if self.kind.replace(kind) != Some(kind) {
            self.board = Board::default();
        }
        if ui.is_enabled() {
            drag(ui, &mut self.board, area.height());
        }
        let display = kind == Kind::Display;
        if self.board.angles == Vec2::ZERO {
            miniature(ui, area, display, kind == Kind::Pico, None);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        static SPLASH: std::sync::OnceLock<egui::ColorImage> = std::sync::OnceLock::new();
        #[cfg(not(target_arch = "wasm32"))]
        let screen = display.then(|| {
            SPLASH
                .get_or_init(|| lcd::image(panel::View::Splash.pixels(rsk_ui::theme::Theme::Dark)))
        });
        #[cfg(target_arch = "wasm32")]
        let screen = None;
        // Match the static miniature's scale on the first frame of the drag.
        let bounds = Rect::from_center_size(area.center(), area.size() / FIT);
        orbit(ui, &mut self.board, Model::get(kind), bounds, screen);
    }

    pub fn form(&mut self, ui: &mut Ui, r: Rect, display: bool, pico: bool, backend: &str) {
        dots(ui, r, true);
        let (kind, name) = face(display, pico);
        let area = row(r, 31., r.height() - 112.);
        let mut canvas = child(ui, "board preview", r);
        self.show(&mut canvas, inset(area, 20.), kind);
        ui.painter().text(
            row(r, 0., 44.).center(),
            egui::Align2::CENTER_CENTER,
            PREVIEW_HINT,
            mono(),
            tone(ui, SUB),
        );
        ui.painter().text(
            footer(r, 65.).center(),
            egui::Align2::CENTER_CENTER,
            format!("{name}  ·  {backend}"),
            egui::FontId::monospace(12.),
            tone(ui, SUB),
        );
        vertical(ui, r);
    }
}

pub(super) fn panel_rect(object: Rect) -> Rect {
    Model::get(Kind::Display).panel_rect(object)
}

fn fit(area: Rect, size: Vec2) -> Vec2 {
    let scale = (area.width() * FIT / size.x)
        .min(area.height() * FIT / size.y)
        .max(0.01);
    size * scale
}

fn face_input(ui: &mut Ui, d: &mut Device, object: Rect, kind: Kind, keys: bool, flat: bool) {
    if d.status["bootloader"] == true {
        d.contact = None;
        if kind == Kind::Display && !d.board.rear {
            fill(ui, panel_rect(object), FIELD);
        }
    } else if d.board.accepts_input() {
        if kind == Kind::Display {
            let image = if flat { object } else { panel_rect(object) };
            // Reserve the touchscreen even while the first frame is loading.
            ui.interact(image, ui.id().with("lcd-drag"), egui::Sense::drag());
            panel(ui, d, image);
        } else {
            boot(ui, d, object, kind == Kind::Pico, keys);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn aspect(ctx: &egui::Context, kind: Kind) -> f32 {
    let size = Model::get(kind).texture(ctx, false).board.size_vec2();
    size.x / size.y
}

pub(super) fn fixed(ui: &mut Ui, d: &mut Device, area: Rect, kind: Kind, keys: bool) {
    let tex = Model::get(kind).texture(ui.ctx(), false);
    let object = Rect::from_center_size(area.center(), fit(area, tex.board.size_vec2()));
    tex.paint(ui, object);
    face_input(ui, d, object, kind, keys, false);
}

pub(super) fn show(ui: &mut Ui, d: &mut Device, r: Rect, prefs: Preferences, keys: bool) {
    let rom = d.status["bootloader"] == true;
    let display = display_model(&d.status);
    let focus = prefs.view == View::Focus;
    let pico = d.board.pico.unwrap_or(prefs.pico);
    let (kind, name) = face(display, pico);
    let dock = !display || rom;
    let top = if focus {
        (r.height() * if dock { 0.10 } else { 0.09 }).max(48.)
    } else {
        56.
    };
    let bottom = if focus {
        if dock {
            (r.height() * 0.21).clamp(128., 184.)
        } else {
            (r.height() * 0.13).max(56.)
        }
    } else if dock {
        104.
    } else {
        72.
    };
    let tools_height = if focus { bottom } else { 54. };
    let stage = if focus {
        r
    } else {
        row(r, top, r.height() - top - bottom)
    };
    dots(ui, stage, prefs.grid);
    let header = inset(row(r, 0., top), 16.);
    let only = Rect::from_center_size(tail(header, 110.).center(), vec2(110., 32.));
    if focus && r.width() >= 500. {
        let corners = r.shrink(36.);
        for corner in [
            corners.left_top(),
            corners.left_bottom(),
            corners.right_bottom(),
        ] {
            icon(ui, corner, Icon::Add, MUTED);
        }
    } else if !focus {
        let head = inset(row(r, 0., top), 20.);
        label(
            ui,
            head,
            if rom {
                "BOOTSEL"
            } else if display {
                "Device display"
            } else {
                "Device button"
            },
            strong(16.),
            INK,
        );
        if head.width() >= 350. {
            right(
                ui,
                cell(head, 0., head.width() - 122.),
                if rom {
                    "PICOBOOT · MSC"
                } else if display {
                    "240 × 320"
                } else {
                    "BOOT"
                },
                MUTED,
            );
        }
    }
    let enter = d.active()
        && ui.is_enabled()
        && ((if focus && r.width() < 480. {
            tool(ui, tail(only, 32.), "Board only", Icon::Window).clicked()
        } else {
            button(ui, only, "Board only", Icon::Window).clicked()
        }) || keys && shortcuts::BOARD_ONLY.tapped(ui.ctx()));
    let bar = if focus {
        let start = if dock { bottom * 0.26 } else { bottom * 0.5 };
        row(r, r.height() - bottom + start - 21., 42.)
    } else {
        row(stage, stage.height() - tools_height, 37.)
    };
    tools(ui, d, bar, prefs, display, keys);
    let flat = !rom && display && d.board.flat.unwrap_or(prefs.flat) && !d.board.rotating();
    let area = if focus {
        row(r, top, r.height() - top - bottom)
    } else {
        row(stage, 8., stage.height() - tools_height - 16.)
    };
    let mut canvas = child(ui, "board", area);
    let zoom = d.board.zoom.unwrap_or(prefs.zoom) as f32 / 100.;
    if !flat && !d.board.modal() && d.board.rotation != Rotation::Locked {
        drag(&mut canvas, &mut d.board, area.height() * zoom);
    }
    if rom || !d.board.accepts_input() {
        d.contact = None;
    }
    if d.board.rotating() {
        let (board, frame) = d.board_frame();
        orbit(
            &canvas,
            board,
            Model::get(kind),
            Rect::from_center_size(area.center(), area.size() * zoom),
            frame,
        );
    } else {
        let tex = (!flat).then(|| Model::get(kind).texture(ui.ctx(), d.board.rear));
        let size = tex
            .as_ref()
            .map_or(vec2(240., 320.), |tex| tex.board.size_vec2());
        let drawn = fit(area, size) * zoom;
        let extent = drawn.max(area.size());
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL,
            )
            .show(&mut canvas, |canvas| {
                let rect = band(canvas, extent.y);
                canvas.set_min_width(extent.x);
                let object = Rect::from_center_size(rect.min + extent * 0.5, drawn);
                if let Some(tex) = tex {
                    tex.paint(canvas, object);
                }
                face_input(canvas, d, object, kind, keys, flat);
            });
    }
    let caption = if d.board.rotating() {
        "Drag to rotate  ·  Input locked"
    } else if d.board.rear {
        "Back  ·  Input locked"
    } else if flat {
        "240 × 320  ·  RGB565"
    } else {
        name
    };
    let at = if focus {
        row(r, 0., top)
    } else {
        row(r, r.height() - bottom + 8., 32.)
    };
    let font = egui::FontId::monospace(12.);
    let size = ui
        .painter()
        .layout_no_wrap(caption.into(), font.clone(), SUB)
        .size()
        .x;
    let tag = Rect::from_center_size(at.center(), vec2(size + if focus { 26. } else { 0. }, 30.));
    if focus {
        fill(ui, tag.expand(4.), SIDE);
        icon(ui, tag.left_center() + vec2(8., 0.), Icon::Chip, SUB);
    }
    label(ui, tail(tag, size + 1.), caption, font, SUB);
    let cy = if focus {
        r.bottom() - bottom * 0.35
    } else {
        r.bottom() - 39.
    };
    if rom {
        let center = egui::pos2(r.center().x, cy);
        if focus {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                "USB bootloader · RP2350",
                mono(),
                tone(ui, SUB),
            );
        } else {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                workspace::boot_info(&d.status),
                mono(),
                tone(ui, BLUE),
            );
            ui.painter().text(
                center + vec2(0., 21.),
                egui::Align2::CENTER_CENTER,
                "Restart to boot from flash.",
                small(),
                tone(ui, SUB),
            );
        }
    } else if dock && let Some(actions) = buttons::Row::board(d, prefs.hold_ms) {
        let size = if focus {
            vec2(320., 62.)
        } else {
            vec2(263., 39.)
        };
        let dock = Rect::from_center_size(egui::pos2(r.center().x, cy), size);
        let controls = if focus {
            ui.painter().rect_filled(dock, 10, tone(ui, BG));
            outline(ui, dock, LINE);
            dock.shrink(ui.spacing().item_spacing.x)
        } else {
            dock
        };
        actions.show(ui, d, controls, prefs.shortcuts);
    } else if dock && !focus {
        let status = if d.state() == State::Waiting {
            "Input locked"
        } else if d.status["build"]["presence"] == "auto" {
            "Auto-confirm (test only)"
        } else {
            "No input requested"
        };
        ui.painter().text(
            egui::pos2(r.center().x, cy),
            egui::Align2::CENTER_CENTER,
            status,
            small(),
            tone(ui, SUB),
        );
    }
    if enter {
        d.contact = None;
        d.board.lock();
        d.board.only = true;
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
