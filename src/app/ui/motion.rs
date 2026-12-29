// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! The OS preference and window focus can suppress motion without overwriting
//! the user's preference. A platform query never runs on the render thread.

use super::*;
use egui::{Context, Id, Vec2};

pub(super) const HOVER: f32 = 0.160;
const SWITCH: f64 = 0.230;
pub(super) const THEME: f64 = 0.460;

// Headless and software renderers can present without vsync. Pace only the
// next decorative frame. Input and device updates still wake the UI directly.
pub(super) fn next_frame(ctx: &Context) {
    wake_after(ctx, Duration::from_secs_f64(1. / 120.));
}

fn read_preference() -> Option<bool> {
    use std::process::Command;

    #[cfg(target_os = "macos")]
    let output = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e",
            "ObjC.import('AppKit'); $.NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion"])
        .output().ok()?;
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        let root = PathBuf::from(std::env::var_os("SystemRoot")?);
        Command::new(root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .creation_flags(0x0800_0000)
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "-not [Windows.UI.ViewManagement.UISettings,Windows.UI.ViewManagement,ContentType=WindowsRuntime]::new().AnimationsEnabled"])
            .output().ok()?
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .to_ascii_lowercase();
    let on = value.parse::<bool>().ok()?;
    Some(if cfg!(any(target_os = "macos", windows)) {
        on
    } else {
        !on
    })
}

#[derive(Default)]
pub(super) struct Motion {
    active: bool,
    reduced: Option<bool>,
    query: Option<Job<Option<bool>>>,
}

impl Motion {
    pub fn update(&mut self, ctx: &Context, prefs: Preferences) {
        let active = ctx.input(|i| i.focused && i.viewport().minimized != Some(true));
        if active && !self.active && self.query.is_none() {
            self.query = Some(Job::spawn(ctx, || Ok(read_preference())));
        }
        self.active = active;
        if let Some(result) = Job::take(&mut self.query) {
            self.reduced = result.ok().flatten().or(self.reduced).or(Some(false));
        }
        let allow = active && self.reduced == Some(false);
        if permitted(ctx) != allow {
            ctx.data_mut(|d| d.insert_temp(Id::new("motion-allowed"), allow));
            prefs.apply(ctx);
        }
    }
}

pub(super) fn permitted(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new("motion-allowed")).unwrap_or(true))
}

#[derive(Clone, Copy)]
struct Slide {
    row: Option<Id>,
    from: Vec2,
    target: Vec2,
    start: f64,
}

impl Slide {
    fn sample(self, time: f64) -> Vec2 {
        let t = ((time - self.start) / SWITCH).clamp(0., 1.) as f32;
        self.target + (self.from - self.target) * (1. - t).powi(3)
    }
}

/// Use offsets from the container so a resize never slides the control.
pub(super) fn slide(ui: &Ui, id: Id, target: Vec2) -> Vec2 {
    slide_to(ui, id, target, None)
}

pub(super) fn sidebar_row(ui: &Ui, selected: Option<(Id, Rect)>) -> Option<Rect> {
    let id = ui.id().with("sidebar selection");
    let Some((item, rect)) = selected else {
        ui.data_mut(|d| d.remove::<Slide>(id));
        return None;
    };
    let panel = ui.max_rect();
    let target = vec2(rect.top() - panel.top(), rect.height());
    let pos = slide_to(ui, id, target, Some(item));
    Some(row(rect, pos.x - target.x, pos.y))
}

fn slide_to(ui: &Ui, id: Id, target: Vec2, row: Option<Id>) -> Vec2 {
    let time = ui.input(|i| i.time);
    let enabled = ui.style().animation_time > 0.;
    let pos = ui.ctx().data_mut(|d| {
        let slide = d.get_temp_mut_or_insert_with(id, || Slide {
            row,
            from: target,
            target,
            start: time,
        });
        // Scrolling or resizing moves the same row. Only a change of
        // selection should start a new transition.
        if !enabled || row.is_some() && row == slide.row && slide.target != target {
            slide.from = target;
            slide.target = target;
        } else if slide.target != target {
            slide.from = slide.sample(time);
            slide.start = time;
            slide.target = target;
        }
        slide.row = row;
        slide.sample(time)
    });
    if pos != target {
        next_frame(ui.ctx());
    }
    pos
}

pub(super) fn indicator(ui: &Ui, strip: Rect, left: f32, width: f32) {
    let pos = slide(ui, ui.id().with("view-indicator"), vec2(left, width));
    let r = cell(strip, pos.x, pos.y);
    ui.painter().rect_filled(r, 7, tone(ui, RAISED));
    outline(ui, r, BORDER);
}

pub(super) fn changed(ui: &Ui, id: Id, r: Rect, value: bool, color: egui::Color32) {
    let time = ui.input(|i| i.time);
    let enabled = ui.style().animation_time > 0.;
    let elapsed = ui.ctx().data_mut(|d| {
        let (previous, since) = d.get_temp_mut_or_insert_with(id, || (value, f64::NEG_INFINITY));
        if *previous != value {
            *previous = value;
            *since = time;
        }
        if !enabled {
            *since = f64::NEG_INFINITY;
        }
        time - *since
    });
    if (0.0..THEME).contains(&elapsed) {
        let t = (elapsed / THEME) as f32;
        let stroke = egui::Stroke::new(1.5_f32, tone(ui, color).gamma_multiply((1. - t).powi(2)));
        ui.painter()
            .rect_stroke(r, 7, stroke, egui::StrokeKind::Inside);
        next_frame(ui.ctx());
    }
}
