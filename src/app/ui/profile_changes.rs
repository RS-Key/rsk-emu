// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use profile::history::Update;

pub(super) const TITLE: &str = "Profile updated";

pub(super) fn find<'a>(
    updates: &'a profile::history::Updates,
    device: &Value,
) -> Option<&'a Update> {
    let id = device["id"]
        .as_str()
        .or_else(|| device["device_id"].as_str())
        .or_else(|| device["session"].as_str())?;
    updates.get(id)
}

const BADGE_WIDTH: f32 = 136.;

pub(super) fn badge(ui: &Ui, r: Rect) {
    let a = cell(r, 0., BADGE_WIDTH).shrink2(vec2(0., (r.height() - 26.) / 2.));
    ui.painter().rect_filled(a, 6, tone(ui, PICK));
    icon(ui, a.left_center() + vec2(16., 0.), Icon::Profiles, BLUE);
    label(ui, rest(a, 31.), TITLE, small(), BLUE);
}

pub(super) fn notice(ui: &mut Ui, d: &mut Device, area: Rect, update: Option<&Update>) -> Rect {
    let Some(update) = update else { return area };
    let r = row(area, 0., 36.);
    let res = click(ui, r, "profile-update", TITLE);
    fill(ui, r, if res.hovered() { RAISED } else { SIDE });
    let a = inset(r, if r.width() > 560. { 20. } else { 8. });
    badge(ui, a);
    let name_width = a.width() - BADGE_WIDTH - 144.;
    if name_width > 80. {
        label(
            ui,
            cell(a, BADGE_WIDTH + 12., name_width),
            &update.name,
            small(),
            SUB,
        );
    }
    label(
        ui,
        cell(a, a.width() - 114., 96.),
        "View changes",
        small(),
        BLUE,
    );
    icon(ui, a.right_center() - vec2(8., 0.), Icon::Next, BLUE);
    if res.has_focus() {
        outline(ui, r, BLUE);
    }
    if res
        .on_hover_text(format!(
            "Compare {} with the profile at creation",
            update.name
        ))
        .clicked()
    {
        d.tab = Tab::Settings;
        d.reveal_profile = true;
    }
    below(area, r.height())
}

fn display(key: &str, value: &Value) -> String {
    if value.is_null() {
        return "Default".into();
    }
    match (key, value) {
        ("board", Value::String(s)) => hardware::board_name(s).into(),
        ("usb", Value::String(s)) => match s.as_str() {
            "RSKey" => "RS-Key",
            "Yubikey5" => "YubiKey 5",
            _ => "Custom",
        }
        .into(),
        ("vid" | "pid", Value::Number(n)) => format!("{:04X}", n.as_u64().unwrap_or_default()),
        ("timeout", _) => format!("{value} s"),
        ("enabled" | "interfaces", Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(editor::app_label)
            .collect::<Vec<_>>()
            .join(", "),
        (_, Value::Bool(v)) => if *v { "On" } else { "Off" }.into(),
        _ => metadata::value(value),
    }
}

fn line_item(ui: &mut Ui, cells: [&str; 3], header: bool) {
    ui.add_space(7.);
    ui.columns(3, |columns| {
        for (i, (column, text)) in columns.iter_mut().zip(cells).enumerate() {
            let color = if header || i == 1 {
                SUB
            } else if i == 2 {
                BLUE
            } else {
                INK
            };
            let font = if header { small() } else { body() };
            let text = egui::RichText::new(text)
                .font(font)
                .color(tone(column, color));
            column.add(egui::Label::new(text).wrap().selectable(true));
        }
    });
    ui.add_space(7.);
    let divider = band(ui, 1.);
    line(ui, divider);
}

pub(super) fn show(ui: &mut Ui, update: &Update) {
    let before = &update.original;
    let now = &update.current;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(12., 0.);
        ui.colored_label(
            tone(ui, SUB),
            format!(
                "Changes to the “{}” profile apply only to new keys.",
                update.name
            ),
        );
        ui.add_space(8.);
        line_item(ui, ["Setting", "At creation", "Current profile"], true);
        for (key, name) in [
            ("board", "Board"),
            ("revision", "RS-Key revision"),
            ("features", "Firmware features"),
            ("interfaces", "USB interfaces"),
            ("usb", "USB identity"),
            ("vid", "USB VID"),
            ("pid", "USB PID"),
            ("manufacturer", "Manufacturer"),
            ("product", "Product"),
            ("timeout", "Presence timeout"),
            ("enabled", "Enabled applications"),
            ("brightness", "Idle LED brightness"),
            ("always_uv", "Always require user verification"),
            ("min_pin_length", "Minimum PIN length"),
        ] {
            if before[key] != now[key] {
                line_item(
                    ui,
                    [name, &display(key, &before[key]), &display(key, &now[key])],
                    false,
                );
            }
        }
        let mut hidden = |name: &str, a: &Value, b: &Value| {
            if a != b {
                let old = if a.is_null() { "Not set" } else { "Set" };
                let new = if b.is_null() {
                    "Not set"
                } else if a.is_null() {
                    "Set"
                } else {
                    "Changed"
                };
                line_item(ui, [name, old, new], false);
            }
        };
        hidden("Chip ID", &before["chip_id"], &now["chip_id"]);
        hidden("USB serial", &before["serial"], &now["serial"]);
        for (app, field, name) in editor::CREDENTIALS {
            let name = match (app, field) {
                ("otp", "slot1") => "HOTP slot 1",
                ("otp", "slot2") => "HOTP slot 2",
                _ => name,
            };
            hidden(name, &before[app][field], &now[app][field]);
        }
    });
}
