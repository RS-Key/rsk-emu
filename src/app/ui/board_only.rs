// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use egui::{Context, Pos2, Vec2, ViewportCommand, WindowLevel};
#[cfg(not(target_arch = "wasm32"))]
use serde::{Deserialize, Serialize};

pub(super) const TOOLBAR: f32 = 56.;
pub(super) const PROMPT_HEIGHT: f32 = 54.;
#[cfg(not(target_arch = "wasm32"))]
const MIN_SIZE: Vec2 = vec2(208., 280.);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Placement {
    size: Option<[u32; 2]>,
    position: Option<[i32; 2]>,
    pinned: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Window {
    size: Vec2,
    position: Option<Pos2>,
    maximized: bool,
    fullscreen: bool,
    compact_size: Vec2,
    compact_seen: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Window {
    fn shrink(ctx: &Context, kind: board::Kind, saved: Placement) -> Self {
        let requested = match saved.size {
            Some([w, h]) => vec2(w as f32, h as f32),
            None => {
                let height = 528.;
                vec2(
                    (height * board::aspect(ctx, kind)).round(),
                    height + TOOLBAR,
                )
            }
        };
        let window = ctx.input(|i| {
            let viewport = i.viewport();
            let available = viewport
                .monitor_size
                .unwrap_or(i.screen_rect().size().max(requested));
            Self {
                size: i.screen_rect().size(),
                position: viewport.outer_rect.map(|r| r.min),
                maximized: viewport.maximized == Some(true),
                fullscreen: viewport.fullscreen == Some(true),
                compact_size: requested.min(available).max(MIN_SIZE),
                compact_seen: false,
            }
        });
        if window.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if window.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_SIZE));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(window.compact_size));
        if let Some(pos) = window.position {
            let target = match saved.position {
                Some([x, y]) => egui::pos2(x as f32, y as f32),
                None => pos + ((window.size - window.compact_size) * 0.5).round(),
            };
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target));
            if saved.pinned {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
            }
        }
        window
    }

    fn observe(&mut self, ctx: &Context, saved: &mut Placement) {
        ctx.input(|i| {
            let v = i.viewport();
            let size = i.screen_rect().size().round();
            // The window manager may deliver the move before it accepts the resize.
            if v.minimized == Some(true)
                || v.maximized == Some(true)
                || v.fullscreen == Some(true)
                || size.x < MIN_SIZE.x
                || size.y < MIN_SIZE.y
                || (!self.compact_seen && size == self.size.round() && size != self.compact_size)
            {
                return;
            }
            self.compact_seen = true;
            if size != self.compact_size.round() {
                self.compact_size = size;
                saved.size = Some([size.x as u32, size.y as u32]);
            }
            if let Some(rect) = v.outer_rect {
                saved.position = Some([rect.min.x.round() as i32, rect.min.y.round() as i32]);
            }
        });
    }

    fn pin_button(&self, ui: &mut Ui, r: Rect, saved: &mut Placement) {
        if self.position.is_none() {
            icon(ui, r.center(), Icon::Pin, MUTED);
            ui.interact(r, ui.id().with("pin-window"), egui::Sense::hover())
                .on_hover_text("Use your window manager to keep this window on top.");
            return;
        }
        let hint = if saved.pinned {
            "Unpin window"
        } else {
            "Keep window on top"
        };
        let res = click(ui, r, "pin-window", hint).on_hover_text(hint);
        if res.clicked() {
            saved.pinned = !saved.pinned;
            let level = if saved.pinned {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            };
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::WindowLevel(level));
        }
        if saved.pinned || res.hovered() {
            let bg = if saved.pinned { PICK } else { RAISED };
            ui.painter().rect_filled(r, 6, tone(ui, bg));
        }
        if res.has_focus() {
            outline(ui, r, BLUE);
        }
        icon(
            ui,
            r.center(),
            Icon::Pin,
            if saved.pinned || res.hovered() {
                BLUE
            } else {
                SUB
            },
        );
    }

    fn restore(self, ctx: &Context, saved: Placement) {
        if self.position.is_some() && saved.pinned {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_WINDOW));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.size));
        if let Some(pos) = self.position {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        if self.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        if self.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
    }
}

impl Desktop {
    pub(super) fn board_only(&mut self, ui: &mut Ui) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = &mut self.expanded {
            window.observe(ui.ctx(), &mut self.prefs.board_only);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let keys = self.expanded.is_some() && self.shortcuts(ui.ctx());
        #[cfg(target_arch = "wasm32")]
        let keys = self.shortcuts(ui.ctx());
        if let Page::Key(path) = &self.page
            && let Some(d) = self.devices.get_mut(path)
            && d.board.only
            && d.active()
        {
            let (kind, _) = board::face(
                board::display_model(&d.status),
                d.board.pico.unwrap_or(self.prefs.pico),
            );
            #[cfg(not(target_arch = "wasm32"))]
            let window = self
                .expanded
                .get_or_insert_with(|| Window::shrink(ui.ctx(), kind, self.prefs.board_only));
            let bounds = ui.max_rect();
            fill(ui, bounds, SIDE);
            let header = row(bounds, 0., TOOLBAR);
            shell::brand(ui, header, &mut self.logo, true);
            let actions = tail(header.shrink2(vec2(8., 12.)), 68.);
            #[cfg(not(target_arch = "wasm32"))]
            window.pin_button(ui, cell(actions, 0., 32.), &mut self.prefs.board_only);
            let back = tail(actions, 32.);
            let exit = tool(ui, back, "Show full interface (Esc)", Icon::Expand).clicked()
                || ui.is_enabled() && ui.input(|i| i.focused) && shortcuts::LOCK.tapped(ui.ctx())
                || keys && shortcuts::BOARD_ONLY.tapped(ui.ctx());
            let mut area = below(bounds, TOOLBAR);
            if d.temporary() {
                workspace::temporary_badge(ui, row(area, 4., 24.));
                area = below(area, 28.);
            }
            let mut canvas = child(ui, ("board-only", path), area);
            if exit {
                canvas.disable();
            }
            let mut board_area = area;
            if kind != board::Kind::Display
                && d.status["bootloader"] != true
                && let Some(prompt) = buttons::Row::prompt(d)
            {
                let bar = footer(area, PROMPT_HEIGHT);
                board_area.max.y = bar.top();
                fill(&canvas, bar, BG);
                let controls =
                    Rect::from_center_size(bar.center(), vec2(bar.width().min(320.), bar.height()))
                        .shrink(8.);
                prompt.show(&mut canvas, d, controls, self.prefs.shortcuts);
            }
            board::fixed(&mut canvas, d, board_area, kind, keys && !exit);
            if !exit {
                return true;
            }
            d.contact = None;
            d.board.lock();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = self.expanded.take() {
            window.restore(ui.ctx(), self.prefs.board_only);
            ui.ctx().request_repaint();
            // The window manager applies the larger minimum after this frame.
            return true;
        }
        false
    }
}

#[cfg(test)]
#[path = "board_only_tests.rs"]
mod tests;
