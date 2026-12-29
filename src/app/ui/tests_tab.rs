// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) struct Settings {
    pub path: String,
    cycles: u32,
    interval: u32,
    timeout: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            path: String::new(),
            cycles: 1,
            interval: 0,
            timeout: 3600,
        }
    }
}
fn progress(d: &Device) -> String {
    let series = &d.status["series"];
    if series.is_object() {
        format!("{} / {}", series["completed"], series["count"])
    } else {
        "Not running".into()
    }
}
fn recording_pane(ui: &mut Ui, d: &mut Device, head: Rect) {
    let active = d.recording();
    right(
        ui,
        head,
        if active { "Recording" } else { "Idle" },
        if active { GOOD } else { MUTED },
    );
    let field = band(ui, 26.);
    label(ui, field, "Report directory", body(), SUB);
    let controls = band(ui, 34.);
    ui.add_space(14.);
    let action = band(ui, 34.);
    let mut slot = child(ui, "record", controls.union(action));
    if active {
        let dir = metadata::value(&d.status["record"]);
        label(ui, controls, &dir, mono(), INK);
        if click(&mut slot, controls, "path", "Copy directory")
            .on_hover_text(&dir)
            .clicked()
        {
            ui.ctx().copy_text(dir);
        }
        capture::stop(&mut slot, d, cell(action, 0., 156.));
    } else {
        if d.browse.is_some() || !d.can("record") {
            slot.disable();
        }
        input(
            &mut slot,
            cell(controls, 0., controls.width() - 114.),
            &mut d.tests.path,
            "Emulator library",
        );
        if button(&mut slot, tail(controls, 106.), "Browse…", Icon::Folder).clicked() {
            d.browse = Some(dialogs::browse(ui.ctx(), dialogs::Kind::Folder));
        }
        let directory = path(&d.tests.path);
        capture::start(&mut slot, d, cell(action, 0., 156.), directory.as_deref());
    }
}
fn number(ui: &mut Ui, r: Rect, name: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>) {
    label(ui, row(r, 0., 26.), name, body(), SUB);
    let r = row(r, 28., 32.);
    fill(ui, r, FIELD);
    outline(ui, r, BORDER);
    ui.place(r, egui::DragValue::new(v).range(range));
}
fn reconnect_pane(ui: &mut Ui, d: &mut Device, head: Rect) {
    let running = d.status["series"].is_object();
    right(
        ui,
        head,
        if running { "Running" } else { "Idle" },
        if running { GOOD } else { MUTED },
    );
    if !session::enabled(&d.status, "cycle") && !running {
        let hint = band(ui, 28.);
        label(
            ui,
            hint,
            "Connect with a local USB/IP client to run reconnect tests.",
            body(),
            SUB,
        );
        return;
    }
    let a = band(ui, 60.);
    ui.add_space(14.);
    let action = band(ui, 34.);
    let mut fields = child(ui, "cycles", a.union(action));
    let ready = d.can("cycle") && d.status["ready"] == true;
    if !ready {
        fields.disable();
    }
    let width = (a.width() - 32.) / 3.;
    number(
        &mut fields,
        cell(a, 0., width),
        "Cycles",
        &mut d.tests.cycles,
        1..=1000,
    );
    number(
        &mut fields,
        cell(a, width + 16., width),
        "Interval (ms)",
        &mut d.tests.interval,
        0..=60000,
    );
    number(
        &mut fields,
        tail(a, width),
        "Time limit (seconds)",
        &mut d.tests.timeout,
        1..=86400,
    );
    if running {
        label(ui, action, progress(d), body(), INK);
        if d.cancel.is_none()
            && session::enabled(&d.status, "cancel-cycle")
            && button(ui, tail(action, 154.), "Cancel reconnects", Icon::None).clicked()
        {
            let endpoint = d.path.clone();
            let q = json!({"action":"cancel-cycle","session":d.status["session"]});
            d.cancel = Some(Job::spawn(ui.ctx(), move || ipc::request(&endpoint, q)));
        }
    } else if control(
        &mut fields,
        cell(action, 0., 178.),
        "Run reconnect test",
        Icon::Run,
        PRIMARY,
    )
    .clicked()
    {
        d.send(ui.ctx(),"Running reconnect test…",json!({"action":"cycle","count":d.tests.cycles,"interval":d.tests.interval,"timeout":d.tests.timeout}));
    }
    if !running && !ready {
        let hint = band(ui, 28.);
        label(
            ui,
            hint,
            "Connect the key and wait until it is ready.",
            small(),
            SUB,
        );
    } else if let Some(event) = d.inspector.last_cycle() {
        let mut info = metadata::value(&event["event"]);
        for k in ["completed", "iteration", "elapsed_ms"] {
            if let Some(v) = event.get(k) {
                info.push_str(&format!("    {k} {v}"));
            }
        }
        let status = band(ui, 28.);
        label(ui, status, &info, small(), SUB);
        ui.interact(status, ui.id().with("last"), egui::Sense::hover())
            .on_hover_text(info);
    }
}
pub(super) fn show(ui: &mut Ui, d: &mut Device) {
    sections::panel(ui, "Session recording", |ui, head| {
        recording_pane(ui, d, head)
    });
    sections::panel(ui, "Reconnect test", |ui, head| reconnect_pane(ui, d, head));
}
