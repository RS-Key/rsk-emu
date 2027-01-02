// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) fn value(v: &Value) -> String {
    match v {
        Value::Null => "Not reported".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "None".into(),
        Value::Array(a) => a.iter().map(value).collect::<Vec<_>>().join("  ·  "),
        v => v.to_string(),
    }
}
pub(super) fn transport(s: &Value) -> String {
    match s["transport"].as_str() {
        Some("usbip") if s["host"] == false => "USB/IP export".into(),
        Some("usbip") => "USB/IP".into(),
        _ => value(&s["transport"]),
    }
}
pub(super) fn board(s: &Value) -> &'static str {
    if s["bootloader"] == true {
        "BOOTSEL"
    } else if s["panel"] == true {
        "Touchscreen"
    } else if s["panel"] == false {
        "Button-only"
    } else {
        "Not reported"
    }
}
pub(super) fn raw(ui: &mut Ui, name: &str, v: &Value) {
    let id = ui.id().with(("raw", name));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
    let head = band(ui, 36.);
    let toggle = cell(head, 0., head.width() - 38.);
    let res = click(ui, toggle, id, name);
    if res.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let color = if res.hovered() || res.has_focus() {
        BLUE
    } else {
        SUB
    };
    icon(
        ui,
        toggle.left_center() + vec2(9., 0.),
        if open { Icon::Down } else { Icon::Next },
        color,
    );
    label(ui, rest(toggle, 25.), name, small(), color);
    if tool(
        &mut child(ui, id, head),
        tail(head, 34.),
        "Copy JSON",
        Icon::Copy,
    )
    .clicked()
    {
        ui.ctx().copy_text(format!("{v:#}"));
    }
    if open {
        egui::Frame::new()
            .inner_margin(13)
            .corner_radius(8)
            .fill(tone(ui, FIELD))
            .stroke(egui::Stroke::new(1_f32, tone(ui, LINE)))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(egui::RichText::new(format!("{v:#}")).font(mono()))
                        .selectable(true)
                        .wrap(),
                );
            });
    }
}
fn pair(ui: &mut Ui, name: &str, data: &str, small_row: bool) {
    let r = if small_row {
        inset(band(ui, 27.), 16.)
    } else {
        band(ui, 32.)
    };
    let w = if small_row {
        (r.width() * 0.43).min(170.)
    } else {
        (r.width() * 0.4).min(184.)
    };
    label(ui, cell(r, 0., w - 6.), name, body(), SUB);
    let area = rest(r, w);
    let res = click(ui, area, ("copy", name), name);
    let a = if small_row {
        area
    } else {
        cell(area, 0., area.width() - 24.)
    };
    if !small_row {
        icon(
            ui,
            area.right_center() - vec2(8., 0.),
            Icon::Copy,
            if res.hovered() { INK } else { MUTED },
        );
    }
    label(ui, a, data, mono(), if res.hovered() { BLUE } else { INK });
    if res.has_focus() {
        outline(ui, area, BLUE);
    }
    if res
        .on_hover_text(format!("{data}\nClick to copy"))
        .clicked()
    {
        ui.ctx().copy_text(data.into());
    }
}
fn interfaces(s: &Value) -> String {
    let active = if s["bootloader"] == true {
        s
    } else {
        &s["build"]
    };
    value(&active["interfaces"])
        .replace("  ·  ", " · ")
        .to_uppercase()
}
pub(super) fn summary(ui: &mut Ui, d: &mut Device, r: Rect) {
    let head = row(r, 0., 40.);
    header(ui, head, "Device summary");
    if link(ui, tail(inset(head, 16.), 80.), "Inspect") {
        d.tab = Tab::Settings;
    }
    let s = &d.status;
    let mut body = child(ui, "summary", below(r, 40.));
    egui::ScrollArea::vertical().show(&mut body, |ui| {
        ui.add_space(10.);
        for (name, data) in [
            ("Backend", backend(s).to_owned()),
            ("USB transport", transport(s)),
            ("Interfaces", interfaces(s)),
            ("Attachment", value(&s["attachment"])),
            ("Build", value(&s["build"]["source"])),
        ] {
            pair(ui, name, &data, true);
        }
    });
}
pub(super) fn device_and_build(ui: &mut Ui, s: &Value) {
    let b = &s["build"];
    let input = if s["bootloader"] == true {
        "Disabled in BOOTSEL"
    } else if s["panel"] == true {
        "Touchscreen"
    } else if b["presence"] == "auto" {
        "Auto-confirm (test only)"
    } else {
        "Manual BOOT"
    };
    pair(ui, "Board", board(s), false);
    pair(ui, "Input", input, false);
    pair(ui, "Transport", &transport(s), false);
    pair(ui, "USB interfaces", &interfaces(s), false);
    pair(ui, "RS-Key revision", &value(&b["revision"]), false);
    pair(ui, "Source", &value(&b["source"]), false);
    pair(ui, "Build ID", &value(&b["build_id"]), false);
    ui.add_space(8.);
    ui.collapsing("Device details", |ui| {
        pair(ui, "Session", &value(&s["session"]), false);
        pair(ui, "Backend", backend(s), false);
        pair(ui, "Board ID", &value(&b["board"]), false);
        if s["bootloader"] == true {
            pair(ui, "Mode", "BOOTSEL", false);
        } else {
            pair(ui, "Presence", &value(&b["presence"]), false);
        }
        pair(ui, "Attachment", &value(&s["attachment"]), false);
        if s["bootloader"] == true {
            let (vid, pid) = state::BOOTSEL_IDS;
            pair(ui, "VID / PID", &format!("{vid:04x} / {pid:04x}"), false);
        } else if let (Some(vid), Some(pid)) = (b["vid"].as_u64(), b["pid"].as_u64()) {
            pair(ui, "VID / PID", &format!("{vid:04x} / {pid:04x}"), false);
        }
        let (hid, otp) = if cfg!(target_os = "macos") {
            ("FIDO HID registry ID", "OTP HID registry ID")
        } else {
            ("FIDO HID", "OTP HID")
        };
        for (name, k) in [
            (hid, "hid"),
            (otp, "otp_hid"),
            ("PC/SC reader", "reader"),
            ("Export port", "export_port"),
            ("Recording", "record"),
            ("Control", "control"),
        ] {
            pair(ui, name, &value(&s[k]), false);
        }
    });
    ui.collapsing("Build details", |ui| {
        for (name, k) in [
            ("Emulator version", "version"),
            ("Emulator revision", "emulator_revision"),
            ("Local changes", "modified"),
            ("Source SHA-256", "source_hash"),
            ("Worker SHA-256", "worker_hash"),
            ("Target", "target"),
            ("Control API", "control_api"),
            ("Requested revision", "requested_revision"),
            ("Requested features", "features"),
            ("Active features", "enabled"),
            ("SHA-256", "sha256"),
        ] {
            pair(ui, name, &value(&b[k]), false);
        }
        raw(ui, "Raw build metadata", b);
    });
}

#[cfg(not(target_arch = "wasm32"))]
impl Desktop {
    pub(super) fn key_settings(&mut self, ui: &mut Ui) {
        let Page::Key(path) = &self.page else { return };
        let Some(d) = self.devices.get_mut(path) else {
            return;
        };
        if std::mem::take(&mut d.reveal_profile) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        if let Some(update) = profile_changes::find(&self.library.updates, &d.status) {
            sections::panel(ui, profile_changes::TITLE, |ui, _| {
                profile_changes::show(ui, update)
            });
        }
        let buttons = d.status["panel"] == false && !super::board::display_model(&d.status);
        let bootsel = d.active() && session::enabled(&d.status, "bootsel");
        if buttons || bootsel {
            sections::panel(ui, "Board controls", |ui, _| {
                if buttons {
                    let a = band(ui, 56.);
                    label(ui, a, "Button board", body(), INK);
                    let mut pico = d.board.pico.unwrap_or(self.prefs.pico);
                    let old = pico;
                    dropdown(
                        ui,
                        field_rect(a, 208.),
                        "button-board",
                        if pico { "Token2 Pico" } else { "RP2350-One" },
                        |ui| {
                            ui.selectable_value(&mut pico, false, "RP2350-One");
                            ui.selectable_value(&mut pico, true, "Token2 Pico");
                        },
                    );
                    if old != pico {
                        d.board.lock();
                        d.board.pico = Some(pico);
                    }

                    if d.status["bootloader"] != true {
                        let a = band(ui, 56.);
                        label(ui, a, "Board LED", body(), INK);
                        if button(
                            ui,
                            tail(a, 128.).shrink2(vec2(0., 11.)),
                            "Configure",
                            Icon::Light,
                        )
                        .clicked()
                        {
                            d.board.edit_led();
                        }
                    }
                }
                if bootsel {
                    let a = band(ui, 56.);
                    label(ui, a, "USB bootloader", body(), INK);
                    let mut button_ui = child(ui, "bootsel", a);
                    if !d.can("bootsel") {
                        button_ui.disable();
                    }
                    if button(
                        &mut button_ui,
                        tail(a, 154.).shrink2(vec2(0., 11.)),
                        "Enter BOOTSEL",
                        Icon::Usb,
                    )
                    .clicked()
                    {
                        d.confirm = Some(workspace::Destructive::Bootsel);
                    }
                }
            });
        }
        let mut library = false;
        sections::panel(ui, "Device & build", |ui, head| {
            if d.status["device_id"].is_string() {
                library = link(ui, tail(head, 146.), "Manage in library");
            }
            device_and_build(ui, &d.status);
        });
        if library {
            self.open_section(Section::Library);
        }
    }
}
