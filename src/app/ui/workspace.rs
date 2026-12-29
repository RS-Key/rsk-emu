// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use metadata::{transport, value};

#[derive(Clone, Copy)]
pub(super) enum Destructive {
    Bootsel,
    Stop,
    Restore,
}
impl Destructive {
    fn action(self) -> (&'static str, &'static str) {
        match self {
            Self::Stop => ("Stop", "stop"),
            Self::Bootsel => ("Enter BOOTSEL", "bootsel"),
            Self::Restore => ("Restore initial state", "restore"),
        }
    }
    fn confirm(self, d: &mut Device, ctx: &egui::Context) {
        let (name, op) = self.action();
        let message = match self {
            Self::Bootsel => concat!(
                "Restart this virtual RP2350 in its USB bootloader? This cancels pending requests ",
                "and exposes PICOBOOT and mass storage. Use Restart to boot from flash."
            ),
            Self::Restore => {
                "Disconnect USB, discard changes to this temporary key and restart from its initial state?"
            }
            Self::Stop if session::enabled(&d.status, "restore") => {
                "Disconnect USB and stop this key? Its temporary state will be deleted."
            }
            Self::Stop => "Disconnect USB and stop this key? Its store will remain on disk.",
        };
        let modal = dialog(ctx, (&d.path, op)).show(ctx, |ui| {
            ui.set_width(422.);
            if modal_title(ui, name) {
                d.confirm = None;
            }
            ui.add_space(12.);
            ui.add(egui::Label::new(egui::RichText::new(d.name()).font(strong(16.))).wrap());
            ui.add_space(4.);
            ui.label(message);
            ui.add_space(20.);
            let a = band(ui, 36.);
            let (width, color, progress) = match self {
                Self::Stop => (84., BAD, "Stopping…"),
                Self::Restore => (164., BAD, "Restoring…"),
                Self::Bootsel => (152., PRIMARY, "Entering BOOTSEL…"),
            };
            if button(
                ui,
                cell(a, a.width() - width - 102., 92.),
                "Cancel",
                Icon::None,
            )
            .clicked()
            {
                d.confirm = None;
            }
            let mut confirm = child(ui, "confirm", tail(a, width));
            if !d.can(op) {
                confirm.disable();
            }
            if control(&mut confirm, tail(a, width), name, Icon::None, color).clicked() {
                d.confirm = None;
                d.send(ctx, progress, json!({"action":op}));
            }
        });
        if modal.should_close() {
            d.confirm = None;
        }
    }
}

fn menu_item(ui: &mut Ui, name: &str, glyph: Icon, danger: bool) -> bool {
    let r = band(ui, 34.);
    let res = click(ui, r, name, name);
    if res.hovered() || res.has_focus() {
        ui.painter().rect_filled(r, 6, tone(ui, PICK));
    }
    icon(
        ui,
        r.left_center() + vec2(17., 0.),
        glyph,
        if danger { BAD } else { SUB },
    );
    label(
        ui,
        rest(r, 36.),
        name,
        body(),
        if danger { BAD } else { INK },
    );
    res.clicked()
}

pub(super) fn actions(ui: &mut Ui, d: &mut Device, r: Rect) -> f32 {
    let mut x = r.width();
    if d.active() {
        let menu = tail(r, 34.);
        let res = tool(ui, menu, "Key actions", Icon::More);
        let compact = r.width() < 520.;
        style::menu(&res).show(|ui| {
            ui.set_width(220.);
            ui.spacing_mut().interact_size.y = 34.;
            ui.style_mut().visuals.button_frame = false;
            if menu_item(ui, "Tests & recordings", Icon::Test, false) {
                d.tab = Tab::Tests;
                ui.close();
            }
            if menu_item(ui, "Device & build", Icon::Chip, false) {
                d.tab = Tab::Build;
                ui.close();
            }
            if compact {
                for (name, op) in [
                    ("Wake", "wake"),
                    ("Restart", "power-cycle"),
                    ("Disconnect", "disconnect"),
                    ("Connect", "connect"),
                ] {
                    if session::enabled(&d.status, op)
                        && ui.add_enabled(d.can(op), egui::Button::new(name)).clicked()
                    {
                        d.send(ui.ctx(), "Updating key…", json!({"action":op}));
                        ui.close();
                    }
                }
            }
            ui.separator();
            if let Some(controller) = d.status["controller"].as_str() {
                ui.label(format!("Input held by {controller}"));
                if ui.button("Take control").clicked() {
                    d.send(ui.ctx(), "Taking control", json!({"action":"take-control"}));
                    ui.close();
                }
            }
            if d.status["paused"] == true && ui.button("Resume").clicked() {
                d.send(ui.ctx(), "Resuming", json!({"action":"resume"}));
                ui.close();
            }
            for item in [
                Destructive::Bootsel,
                Destructive::Restore,
                Destructive::Stop,
            ] {
                let (name, op) = item.action();
                let (glyph, danger) = match item {
                    Destructive::Stop => (Icon::Unlink, true),
                    Destructive::Restore => (Icon::Refresh, false),
                    Destructive::Bootsel => (Icon::Usb, false),
                };
                if session::enabled(&d.status, op)
                    && ui
                        .add_enabled_ui(d.can(op), |ui| menu_item(ui, name, glyph, danger))
                        .inner
                {
                    d.confirm = Some(item);
                    ui.close();
                }
            }
        });
        x -= 44.;
        if compact {
            return x;
        }
        let usb = if d.status["ready"] == true {
            ("Disconnect", "disconnect", Icon::Unlink, 120.)
        } else {
            ("Connect", "connect", Icon::Link, 102.)
        };
        for (name, op, symbol, w) in [
            ("Wake", "wake", Icon::Display, 84.),
            ("Restart", "power-cycle", Icon::Refresh, 96.),
            usb,
        ] {
            if !session::enabled(&d.status, op) {
                continue;
            }
            let a = cell(r, x - w, w);
            let mut action = child(ui, op, a);
            if !d.can(op) {
                action.disable();
            }
            if button(&mut action, a, name, symbol).clicked() {
                d.send(
                    ui.ctx(),
                    match op {
                        "wake" => "Waking…",
                        "connect" => "Connecting…",
                        "disconnect" => "Disconnecting…",
                        _ => "Restarting…",
                    },
                    json!({"action":op}),
                );
            }
            x -= w + 8.;
        }
    }
    x
}
pub(super) fn connection(ui: &Ui, d: &Device, r: Rect) {
    const EXPORT_ONLY: &str = "Export only";
    let state = d.state();
    let export = d.active() && d.status["host"] == false && d.status["transport"] == "usbip";
    let boot = d.active() && d.status["bootloader"] == true;
    let show_export = export && state == State::Export && !boot;
    let (label_text, c) = if boot {
        ("BOOTSEL", BLUE)
    } else if show_export {
        (EXPORT_ONLY, BLUE)
    } else if state == State::Waiting && d.status["usb"] == true {
        State::Ready.caption()
    } else {
        state.caption()
    };
    ui.painter()
        .circle_filled(r.left_center() + vec2(4., 0.), 4., tone(ui, c));
    let end = label(
        ui,
        rest(r, 16.),
        label_text,
        body(),
        if c == GOOD { SUB } else { c },
    ) + 16.;
    icon(
        ui,
        r.left_center() + vec2(end + 32., 0.),
        shell::engine(&d.status),
        SUB,
    );
    label(ui, cell(r, end + 9., 12.), "·", small(), MUTED);
    let engine = backend(&d.status);
    let detail = if r.width() - end < 185. {
        if export && !show_export {
            EXPORT_ONLY
        } else {
            engine
        }
        .to_owned()
    } else {
        let usb = if show_export {
            "USB/IP".into()
        } else if export {
            EXPORT_ONLY.into()
        } else {
            transport(&d.status)
        };
        format!("{engine}   ·   {usb}")
    };
    label(ui, rest(r, end + 48.), detail, small(), SUB);
    ui.interact(r, ui.id().with("connection"), egui::Sense::hover())
        .on_hover_text(format!(
            "{} · {} · {} · Attachment {}",
            d.name(),
            metadata::board(&d.status),
            transport(&d.status),
            value(&d.status["attachment"])
        ));
}
pub(super) fn heading(ui: &Ui, d: &Device, r: Rect, font: egui::FontId) -> Rect {
    let available = r.width() - 28.;
    let natural = ui
        .painter()
        .layout_no_wrap(d.name().into(), font.clone(), INK)
        .size()
        .x;
    let mut font = font;
    if natural > available {
        font.size =
            (font.size * (available - 2.) / natural).max(if font.size >= 30. { 21. } else { 16. });
    }
    let w = label(ui, cell(r, 0., available), d.name(), font, INK);
    icon(ui, r.left_center() + vec2(w + 16., 0.), Icon::Down, SUB);
    cell(r, 0., w + 28.)
}

pub(super) fn toolbar(ui: &mut Ui, d: &mut Device, r: Rect) -> Rect {
    line(ui, r);
    let a = inset(row(r, 16., 35.), 24.);
    let mut x = actions(ui, d, a);
    let rec = d.status["record"].is_string();
    let w = if rec { 118. } else { 96. };
    if x > w + 350. && d.active() {
        let b = cell(a, x - w, w);
        if button(
            ui,
            b,
            if rec { "Recording" } else { "Record" },
            Icon::Record,
        )
        .clicked()
        {
            d.tab = Tab::Tests;
        }
        motion::changed(ui, ui.id().with("record-change"), b, rec, BLUE);
        x -= w + 10.;
    }
    let head = heading(
        ui,
        d,
        cell(a, 0., (x - 270.).clamp(115., 320.)),
        strong(22.),
    );
    vertical(ui, cell(a.shrink2(vec2(0., 8.)), head.width() + 16., 1.));
    connection(ui, d, cell(a, head.width() + 34., x - head.width() - 42.));
    head
}
fn pending(ui: &mut Ui, d: &mut Device, r: Rect) {
    fill(ui, r, ALERT);
    fill(ui, cell(r, 0., 2.), AMBER);
    icon(ui, r.left_center() + vec2(30., 0.), Icon::Alert, AMBER);
    let request = d.status["request"].as_str().unwrap_or_default();
    let matching = d.prompt["request"] == request;
    let kind = if matching {
        match d.prompt["kind"].as_str() {
            Some("selection") => "Selection requested",
            Some("pin") => "PIN requested",
            Some("presence") => "User presence requested",
            _ => "Input requested",
        }
    } else {
        "Input requested"
    };
    let context = if d.status["panel"] == true {
        "Use the touchscreen"
    } else {
        "User presence"
    };
    let id = request.rsplit('/').next().unwrap_or_default();
    let sub = format!("{}   ·   {context}   ·   Request {id}", d.name());
    let a = rest(r, 50.);
    label(
        ui,
        row(a, 10., 24.),
        kind,
        egui::FontId::proportional(16.),
        AMBER,
    );
    label(
        ui,
        cell(row(a, 34., 24.), 0., a.width() - 248.),
        sub,
        small(),
        INK,
    );
    if !matching || !d.board.accepts_input() {
        return;
    }
    response(
        ui,
        d,
        tail(inset(r, 16.), 202.).shrink2(vec2(0., 15.)),
        false,
    );
}
pub(super) fn response(ui: &mut Ui, d: &mut Device, r: Rect, shortcuts: bool) {
    if !d.board.accepts_input()
        || d.prompt["request"] != d.status["request"]
        || !d.status["request"].is_string()
    {
        return;
    }
    let mut actions = child(ui, ("presence", input_id(d)), r);
    let can = |op| session::enabled(&d.prompt, op) && d.can(op);
    let touch = can("touch");
    let deny = can("deny");
    let big = r.height() > 40.;
    let gap = ui.spacing().item_spacing.x;
    let deny_width = if big { 76. } else { 64. };
    if touch {
        let button = d.status["panel"] == false;
        let name = if button { "Press BOOT" } else { "Confirm" };
        let a = cell(r, 0., r.width() - if deny { deny_width + gap } else { 0. });
        let res = click(&mut actions, a, "touch", name);
        ui.painter().rect_filled(a, 8, tone(ui, PRIMARY));
        if res.has_focus() || res.hovered() {
            outline(ui, a, INK);
        }
        let padding = if big {
            16.
        } else {
            ui.spacing().button_padding.x
        };
        let content = inset(a, padding);
        let fs = if big { 15. } else { 13. };
        icon(
            ui,
            content.left_center() + vec2(8., 0.),
            Icon::Pointer,
            ON_ACTION,
        );
        label(ui, rest(content, 16. + gap), name, strong(fs), ON_ACTION);
        if button && shortcuts && a.width() >= 160. {
            let kbd = tail(content, 56.)
                .shrink2(vec2(0., (a.height() - ui.spacing().interact_size.y) / 2.));
            outline(ui, kbd, ON_ACTION);
            ui.painter().text(
                kbd.center(),
                egui::Align2::CENTER_CENTER,
                shortcuts::CONFIRM.hint(),
                mono(),
                tone(ui, ON_ACTION),
            );
        }
        if res.clicked() {
            d.send(ui.ctx(), "Responding…", json!({"action":"touch"}));
        }
    }
    if deny {
        let a = tail(r, deny_width);
        let res = click(&mut actions, a, "deny", "Deny");
        if res.hovered() || res.has_focus() {
            outline(ui, a, BAD);
        }
        ui.painter().text(
            a.center(),
            egui::Align2::CENTER_CENTER,
            "Deny",
            body(),
            tone(ui, BAD),
        );
        if res.clicked() {
            d.send(ui.ctx(), "Responding…", json!({"action":"deny"}));
        }
    }
}
fn tabs(ui: &mut Ui, d: &mut Device, r: Rect) {
    line(ui, r);
    let mut x = 24.;
    for (tab, name) in [
        (Tab::Workspace, "Board"),
        (Tab::Events, "Events"),
        (Tab::Build, "Device & build"),
        (Tab::Tests, "Tests & recordings"),
    ] {
        let text = if tab == Tab::Events {
            format!("{name}  {}", d.inspector.len())
        } else {
            name.into()
        };
        let w = ui
            .painter()
            .layout_no_wrap(text.clone(), body(), INK)
            .size()
            .x;
        let a = cell(r, x, w);
        let res = click(ui, a, name, name);
        if res.clicked() && tab != d.tab {
            d.inspector.reveal();
            d.board.lock();
            d.tab = tab;
            d.contact = None;
        }
        if d.tab == tab {
            fill(ui, footer(a, 2.), BLUE);
        }
        if res.has_focus() {
            outline(ui, a, BLUE);
        }
        label(
            ui,
            a,
            &text,
            body(),
            if d.tab == tab || res.hovered() {
                INK
            } else {
                SUB
            },
        );
        x += w + 24.;
    }
}
pub(super) fn input_id(d: &Device) -> (Option<&str>, Option<u64>, Option<u64>) {
    (
        d.status["request"].as_str(),
        d.status["attachment"].as_u64(),
        d.status["control_epoch"].as_u64(),
    )
}
pub(super) fn point(r: Rect, p: egui::Pos2) -> [u32; 2] {
    let rel = (p - r.min) / r.size();
    let coord = |f: f32, size: usize| ((f * size as f32) as u32).min(size as u32 - 1);
    [coord(rel.x, panel::WIDTH), coord(rel.y, panel::HEIGHT)]
}
pub(super) fn boot_info(s: &Value) -> String {
    if s["ready"] == true {
        "picotool info -a".into()
    } else if s["host"] == false {
        format!("127.0.0.1:{} · rsk-emu", value(&s["export_port"]))
    } else {
        "Connect USB to use picotool.".into()
    }
}
pub(super) fn gestures(ui: &mut Ui, d: &mut Device, r: Rect) {
    header(ui, row(r, 0., 40.), "Physical button");
    let a = inset(r, 16.);
    if !d.active() {
        label(ui, row(a, 50., 30.), "Button unavailable", body(), SUB);
    } else if session::enabled(&d.status, "button") {
        label(ui, row(a, 50., 30.), "Button gestures", body(), SUB);
        for (i, (name, gesture)) in [("Click", "click"), ("Hold", "hold")]
            .into_iter()
            .enumerate()
        {
            let b = cell(row(a, 86., 32.), i as f32 * 104., 96.);
            let mut action = child(ui, gesture, b);
            if !d.can("button") || d.status["waiting"] == true {
                action.disable();
            }
            if button(&mut action, b, name, Icon::None).clicked() {
                d.send(
                    ui.ctx(),
                    "Sending gesture…",
                    json!({"action":"button","gesture":gesture}),
                );
            }
        }
    } else {
        let auto = d.status["build"]["presence"] == "auto";
        label(
            ui,
            row(a, 50., 30.),
            if auto {
                "Auto-confirm enabled (test only)"
            } else {
                "Manual presence"
            },
            body(),
            if auto { AMBER } else { INK },
        );
        let mut note = child(ui, "note", row(a, 82., 56.));
        note.colored_label(
            tone(&note, SUB),
            if auto {
                "The key answers presence requests automatically."
            } else {
                "Respond to requests above the workspace."
            },
        );
    }
}
fn workspace(ui: &mut Ui, d: &mut Device, r: Rect, prefs: Preferences, keys: bool) {
    let width = (r.width() * 0.40).max(286.).round();
    let left = cell(r, 0., width);
    let right = rest(r, width);
    if d.status["bootloader"] != true && d.status["panel"].is_null() {
        gestures(ui, d, row(left, 0., 180.));
        metadata::summary(ui, d, below(left, 180.));
    } else {
        board::show(ui, d, left, prefs, keys);
    }
    vertical(ui, left);
    if d.inspector.compact(ui, right) {
        d.inspector.reveal();
        d.tab = Tab::Events;
    }
}
fn error_notice(ui: &mut Ui, area: Rect, message: &str) -> f32 {
    let banner = cell(area, 0., area.width() - 85.);
    if ui.visuals().dark_mode {
        warning(ui, row(banner, 0., 32.), message);
        return 32.;
    }
    let text = inset(banner, 12.);
    let color = tone(ui, BAD);
    let mut job = egui::text::LayoutJob::simple(message.to_owned(), small(), color, text.width());
    job.wrap.max_rows = 4;
    let galley = ui.painter().layout_job(job);
    let height = (galley.size().y + 14.).max(32.);
    fill(ui, row(area, 0., height), RED_LINE);
    if galley.elided {
        ui.interact(
            row(banner, 0., height),
            ui.next_auto_id(),
            egui::Sense::hover(),
        )
        .on_hover_text(message);
    }
    let pos = text.min + vec2(0., (height - galley.size().y) * 0.5);
    ui.painter().galley(pos, galley, color);
    height
}

pub(super) fn notices(ui: &mut Ui, d: &mut Device, mut area: Rect) -> Rect {
    if !d.message.is_empty() || d.fault.is_some() {
        let message = if d.message.is_empty() {
            d.fault.as_deref().unwrap_or_default()
        } else {
            &d.message
        };
        let height = error_notice(ui, area, message);
        let dismiss = row(area, (height - 28.) * 0.5, 28.);
        if button(ui, tail(inset(dismiss, 8.), 72.), "Dismiss", Icon::None).clicked() {
            d.message.clear();
            d.fault = None;
        }
        area = below(area, height);
    }
    let series = &d.status["series"];
    let mut tasks = Vec::new();
    if d.tab != Tab::Workspace && d.active() && d.status["record"].is_string() {
        tasks.push(String::from("Recording"));
    }
    if d.active() && series.is_object() {
        tasks.push(format!(
            "Reconnect {} / {}",
            series["completed"], series["count"]
        ));
    } else if let Some(activity) = d.activity {
        tasks.push(activity.into());
    }
    if let Some(owner) = d.status["controller"].as_str() {
        tasks.push(format!("Input held by {owner}"));
    }
    if d.status["paused"] == true {
        tasks.push("Paused".into());
    }
    if !tasks.is_empty() {
        let strip = row(area, 0., 28.);
        fill(ui, strip, PICK);
        label(ui, inset(strip, 16.), tasks.join("   ·   "), small(), BLUE);
        area = below(area, 28.);
    }

    area
}
pub(super) fn show(
    ui: &mut Ui,
    d: &mut Device,
    r: Rect,
    prefs: Preferences,
    keys: bool,
) -> (bool, Rect) {
    board::led_dialog(ui.ctx(), d, prefs.pico);
    if prefs.view == View::Focus {
        d.tab = Tab::Workspace;
        let head = focus::show(ui, d, r, prefs, keys);
        if let Some(item) = d.confirm {
            item.confirm(d, ui.ctx());
        }
        return (d.tab != Tab::Workspace, head);
    }
    let head = toolbar(ui, d, row(r, 0., 68.));
    let mut area = below(r, 68.);
    if d.state() == State::Waiting && (d.tab != Tab::Workspace || d.status["panel"] == true) {
        pending(ui, d, row(area, 0., 68.));
        area = below(area, 68.);
    }
    let area = notices(ui, d, area);
    let a = if d.tab == Tab::Workspace {
        area
    } else {
        tabs(ui, d, row(area, 0., 40.));
        below(area, 40.)
    };
    let mut page = child(ui, ("tab", d.tab as u8), a);
    match d.tab {
        Tab::Workspace => workspace(&mut page, d, a, prefs, keys),
        Tab::Events => d.inspector.show(&mut page),
        Tab::Build => {
            if d.active() {
                metadata::show(&mut page, &d.status, a);
            } else {
                warning(
                    &mut page,
                    row(a, 0., 28.),
                    "Last known device and build information",
                );
                metadata::show(&mut page, &d.status, below(a, 28.));
            }
        }
        Tab::Tests => tests_tab::show(&mut page, d, a),
    }
    if let Some(item) = d.confirm {
        item.confirm(d, ui.ctx());
    }
    (false, head)
}
#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
