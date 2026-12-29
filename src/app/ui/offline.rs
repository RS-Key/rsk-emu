// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::{Align2, Pos2, Stroke};
use inspector::RecordingAction;

fn caption(ui: &Ui, at: Pos2, title: &str, description: &str) {
    ui.painter()
        .text(at, Align2::CENTER_CENTER, title, strong(24.), tone(ui, INK));
    ui.painter().text(
        at + vec2(0., 34.),
        Align2::CENTER_CENTER,
        description,
        body(),
        tone(ui, SUB),
    );
}

impl Desktop {
    pub(super) fn empty_workbench(&mut self, ui: &mut Ui, r: Rect) {
        let center = r.center();
        for (x, (kind, _, _)) in [-72., -12., 60.].into_iter().zip(board::CHOICES) {
            let slot = Rect::from_center_size(center + vec2(x, -82.), vec2(80., 108.));
            board::miniature(
                ui,
                slot,
                kind == board::Kind::Display,
                kind == board::Kind::Pico,
                None,
            );
        }
        let saved = !self.saved_keys().is_empty();
        let hint = if saved {
            "Start a saved key from the library to inspect requests and run tests."
        } else {
            "Create a virtual key to inspect requests and run tests."
        };
        caption(ui, center + vec2(0., 14.), "No active key", hint);
        let actions = Rect::from_center_size(center + vec2(0., 100.), vec2(310., 38.));
        let primary = cell(actions, 0., 148.);
        if saved {
            if control(ui, primary, "Key library", Icon::Folder, PRIMARY).clicked() {
                self.library.browse(library::Kind::Device);
                self.page = Page::Library;
            }
        } else if control(ui, primary, "New virtual key", Icon::Add, PRIMARY).clicked() {
            self.page = Page::New;
        }
        if button(ui, tail(actions, 154.), "Open recording", Icon::Folder).clicked() {
            self.opening = Some(Default::default());
        }
    }

    pub(super) fn recording(&mut self, ui: &mut Ui, r: Rect) {
        if let Some(view) = &mut self.report {
            view.density(self.prefs.compact);
            match view.recording(&mut child(ui, "recording", r)) {
                Some(RecordingAction::Open) => self.opening = Some(Default::default()),
                Some(RecordingAction::Close) => {
                    self.report = None;
                    self.switch_view(View::Timeline);
                }
                None => {}
            }
            return;
        }

        empty_timeline(ui, r, None, &mut self.opening);
    }
}

pub(super) fn empty_timeline(
    ui: &mut Ui,
    r: Rect,
    key: Option<&mut Device>,
    opening: &mut Option<dialogs::Recording>,
) {
    let center = r.center() - vec2(0., 12.);
    let dragging = ui.input(|i| !i.raw.hovered_files.is_empty());
    if dragging {
        let target = r.shrink(16.);
        ui.painter().rect_filled(target, 8, tone(ui, PICK));
        outline(ui, target, BLUE);
    }
    timeline_art(ui, center - vec2(0., 72.));
    let actions = Rect::from_center_size(center + vec2(0., 86.), vec2(328., 38.));
    if let Some(d) = key {
        caption(
            ui,
            center,
            "Not recording",
            "View live events in Workbench or start recording to save new events.",
        );
        capture::start(ui, d, cell(actions, 0., 158.), None);
        if button(ui, tail(actions, 158.), "Open recording", Icon::Folder).clicked() {
            *opening = Some(Default::default());
        }
    } else {
        caption(
            ui,
            center,
            "Session playback",
            "Review recorded events without starting a virtual key.",
        );
        let open = Rect::from_center_size(actions.center(), vec2(158., 38.));
        if control(ui, open, "Open recording", Icon::Folder, PRIMARY).clicked() {
            *opening = Some(Default::default());
        }
    }
    ui.painter().text(
        center + vec2(0., 132.),
        Align2::CENTER_CENTER,
        "Drop a session folder, report.json or trace.zip here.",
        small(),
        tone(ui, SUB),
    );
    if opening.is_none() && ui.memory(|m| m.top_modal_layer().is_none()) {
        let files = ui.input(|i| i.raw.dropped_files.clone());
        if !files.is_empty() {
            *opening = Some(dialogs::Recording::dropped(ui.ctx(), &files));
        }
    }
}

fn timeline_art(ui: &Ui, center: Pos2) {
    let p = ui.painter();
    for (y, start, width, role) in [
        (-20., -84., 68., GOOD),
        (0., -42., 100., BLUE),
        (20., 24., 58., VIOLET),
    ] {
        let middle = center + vec2(0., y);
        let edge = vec2(104., 0.);
        p.line_segment(
            [middle - edge, middle + edge],
            Stroke::new(1_f32, tone(ui, BORDER)),
        );
        let left = middle + vec2(start, 0.);
        let right = left + vec2(width, 0.);
        let color = tone(ui, role);
        p.line_segment([left, right], Stroke::new(3_f32, color));
        p.circle_filled(left, 4., color);
        p.circle_filled(right, 4., color);
    }
    let top = center - vec2(0., 34.);
    p.line_segment(
        [top, center + vec2(0., 34.)],
        Stroke::new(1.5_f32, tone(ui, INK)),
    );
    p.circle_filled(top, 3., tone(ui, INK));
}
