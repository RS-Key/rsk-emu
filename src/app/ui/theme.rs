// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::{Preferences, motion};
use eframe::egui::{self, Color32, Context, Mesh, Pos2, Rect, Vec2};

#[derive(Default)]
pub(super) struct Reveal {
    pending: Option<Capture>,
    cover: Option<Cover>,
}

struct Capture {
    token: egui::UserData,
    frame: u64,
    origin: Pos2,
    rect: Rect,
}

struct Cover {
    texture: egui::TextureHandle,
    start: f64,
    origin: Pos2,
    rect: Rect,
}

impl Reveal {
    pub fn switch(&mut self, ctx: &Context, prefs: Preferences, origin: Pos2) {
        if !prefs.animations || !motion::permitted(ctx) || self.pending.is_some() {
            *self = Self::default();
            prefs.apply(ctx);
            ctx.request_repaint();
            return;
        }
        let token = egui::UserData::new(());
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(token.clone()));
        self.pending = Some(Capture {
            token,
            frame: ctx.cumulative_frame_nr(),
            origin,
            rect: ctx.screen_rect(),
        });
    }

    pub fn frame(&mut self, ctx: &Context, prefs: Preferences) {
        if self.pending.is_none() && self.cover.is_none() {
            return;
        }
        let rect = ctx.screen_rect();
        let pixels = (rect.size() * ctx.pixels_per_point()).round();
        let enabled = prefs.animations && motion::permitted(ctx);
        let now = ctx.input(|i| i.time);
        if let Some(request) = self.pending.take() {
            let image = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot {
                        user_data, image, ..
                    } if *user_data == request.token => Some(image.clone()),
                    _ => None,
                })
            });
            // Glow captures the next rendered frame. Keep the old palette until
            // its reply, and fall back immediately if the renderer skips it.
            if enabled
                && rect == request.rect
                && image.is_none()
                && ctx.cumulative_frame_nr() <= request.frame + 1
            {
                self.pending = Some(request);
                ctx.request_repaint();
            } else {
                prefs.apply(ctx);
                self.cover = image
                    .filter(|image| {
                        let limit = ctx.input(|i| i.max_texture_side);
                        enabled
                            && rect == request.rect
                            && image.width() <= limit
                            && image.height() <= limit
                            && image.size == [pixels.x as usize, pixels.y as usize]
                    })
                    .map(|image| Cover {
                        texture: ctx.load_texture(
                            "Previous theme",
                            egui::ImageData::Color(image),
                            egui::TextureOptions::NEAREST,
                        ),
                        start: now,
                        origin: request.origin,
                        rect,
                    });
            }
        }
        let Some(cover) = &self.cover else { return };
        let elapsed = now - cover.start;
        if !enabled
            || elapsed >= motion::THEME
            || cover.rect != rect
            || cover.texture.size_vec2() != pixels
        {
            self.cover = None;
            return;
        }
        let progress = ease((elapsed / motion::THEME) as f32);
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("theme reveal"));
        ctx.layer_painter(layer)
            .add(cover.mesh(progress, 1. / ctx.pixels_per_point()));
        motion::next_frame(ctx);
    }
}

// Solve the time coordinate of rskey.dev's cubic-bezier(.25, .65, .25, 1).
fn ease(time: f32) -> f32 {
    let cubic = |t: f32, a: f32, b: f32| {
        let s = 1. - t;
        3. * s * t * (s * a + t * b) + t * t * t
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.;
        if cubic(mid, 0.25, 0.25) < time {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic(lo, 0.65, 1.)
}

impl Cover {
    // The old frame covers only the outside of the circle. Screen-space UVs
    // keep the text still, with a single physical pixel of edge smoothing.
    fn mesh(&self, progress: f32, pixel: f32) -> Mesh {
        const SEGMENTS: u32 = 256;
        let mut mesh = Mesh::with_texture(self.texture.id());
        let far = (self.rect.max - self.origin)
            .max(self.origin - self.rect.min)
            .length();
        let radius = far * progress;
        let outside = (far + pixel) / (std::f32::consts::PI / SEGMENTS as f32).cos();
        for i in 0..SEGMENTS {
            let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / SEGMENTS as f32);
            for (r, color) in [
                (radius, Color32::TRANSPARENT),
                (radius + pixel, Color32::WHITE),
                (outside, Color32::WHITE),
            ] {
                let pos = self.origin + dir * r;
                let uv = ((pos - self.rect.min) / self.rect.size()).to_pos2();
                mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
            }
            let a = 3 * i;
            let b = 3 * ((i + 1) % SEGMENTS);
            for (a, b) in [(a, b), (a + 1, b + 1)] {
                mesh.add_triangle(a, b, a + 1);
                mesh.add_triangle(a + 1, b, b + 1);
            }
        }
        mesh
    }
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
