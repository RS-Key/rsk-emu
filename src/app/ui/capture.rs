// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) fn output(path: Option<&Path>) -> Result<PathBuf> {
    match path {
        Some(dir) => Ok(std::path::absolute(dir)?),
        None => Ok(library::root()?.join("recordings")),
    }
}

pub(super) fn start(ui: &mut Ui, d: &mut Device, r: Rect, directory: Option<&Path>) {
    let mut slot = child(ui, "start-recording", r);
    if d.recording() || !d.can("record") || d.browse.is_some() {
        slot.disable();
    }
    if control(&mut slot, r, "Start recording", Icon::Record, PRIMARY)
        .on_hover_text(if directory.is_some() {
            "Save in a new folder under the report directory"
        } else {
            "Save in a new folder in the emulator library"
        })
        .clicked()
    {
        match output(directory) {
            Ok(dir) => d.send(
                ui.ctx(),
                "Starting recording…",
                json!({"action":"record","directory":dir}),
            ),
            Err(e) => d.message = e.to_string(),
        }
    }
}

pub(super) fn stop(ui: &mut Ui, d: &mut Device, r: Rect) {
    let mut slot = child(ui, "stop-recording", r);
    if !d.recording() || !d.can("stop-recording") {
        slot.disable();
    }
    if button(&mut slot, r, "Stop recording", Icon::Stop)
        .on_hover_text("Save and open the recording in Timeline")
        .clicked()
    {
        d.send(
            ui.ctx(),
            "Saving recording…",
            json!({"action":"stop-recording"}),
        );
    }
}

pub(super) fn timeline(
    ui: &mut Ui,
    d: &mut Device,
    prefs: Preferences,
    opening: &mut Option<dialogs::Recording>,
) -> (Rect, bool) {
    let content = ui.max_rect();
    let head = row(content, 0., 68.);
    line(ui, head);
    let bar = inset(row(head, 16., 35.), 24.);
    let live = tail(bar, 133.);
    let active = d.recording();
    let space = bar.width() - live.width() - if active { 312. } else { 16. };
    let heading = workspace::heading(
        ui,
        d,
        cell(bar, 0., (space - 316.).clamp(124., 320.)),
        strong(22.),
    );
    vertical(
        ui,
        cell(bar.shrink2(vec2(0., 8.)), heading.width() + 16., 1.),
    );
    let offset = heading.width() + 35.;
    workspace::connection(ui, d, cell(bar, offset, space - offset));
    let return_live = button(ui, live, "Return to live", Icon::Focus).clicked();
    let area = workspace::notices(ui, d, below(content, 68.));
    if !active {
        offline::empty_timeline(ui, area, Some(d), opening);
        return (heading, return_live);
    }

    let status = cell(bar, space + 6., 102.);
    badge(ui, status, BAD, "Recording");
    if let Some(dir) = d.status["record"].as_str()
        && click(ui, status, "directory", "Copy directory")
            .on_hover_text(dir)
            .clicked()
    {
        ui.ctx().copy_text(dir.into());
    }
    stop(ui, d, cell(bar, space + 110., 142.));
    if tool(
        ui,
        cell(bar, space + 261., 35.),
        "Open recording",
        Icon::Folder,
    )
    .clicked()
    {
        *opening = Some(Default::default());
    }

    d.capture.density(prefs.compact);
    if let Some(view) = d
        .capture
        .review(&mut child(ui, ("review", &d.status["record"]), area))
    {
        let scene = row(view, 0., view.height() - 36.);
        if d.status["bootloader"] == true && d.capture.following() {
            header(ui, scene, "RP2350 · BOOTSEL");
        } else {
            d.capture.monitor(
                ui,
                scene,
                board::display_model(&d.status),
                d.board.pico.unwrap_or(prefs.pico),
                d.screen.as_ref(),
                prefs.grid,
            );
        }
        let waiting = d.state() == State::Waiting;
        label(
            ui,
            inset(footer(view, 36.), 14.),
            if waiting {
                "Awaiting input · Read only"
            } else {
                "Read only"
            },
            small(),
            if waiting { AMBER } else { SUB },
        );
    }
    (heading, return_live)
}
