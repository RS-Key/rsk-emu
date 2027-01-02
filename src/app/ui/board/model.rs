// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

mod surface;
use std::io::{Cursor, Read};
use std::sync::OnceLock;

type Point = [f32; 3];
const PANEL: u8 = 255;

struct Face {
    corners: [usize; 3],
    paint: [u8; 4],
}
struct Mesh {
    points: Vec<Point>,
    faces: Vec<Face>,
    print_scale: Vec2,
    distance: f32,
    panel: Rect,
}

#[derive(Clone)]
pub(super) struct Textures {
    pub board: TextureHandle,
    shadow: TextureHandle,
}

// A quarter-size alpha mask keeps the keyring hole and the narrow USB plug
// in the shadow. Leave room for three standard deviations on every side.
const MASK_HEIGHT: usize = 256;
const MARGIN: usize = 8;

fn silhouette(image: &egui::ColorImage) -> egui::ColorImage {
    let width = image.width() * MASK_HEIGHT / image.height();
    let w = width + MARGIN * 2;
    let h = MASK_HEIGHT + MARGIN * 2;
    let mut mask = vec![0.; w * h];
    for y in 0..MASK_HEIGHT {
        for x in 0..width {
            let at = (
                (2 * x + 1) * image.width() / (2 * width),
                (2 * y + 1) * image.height() / (2 * MASK_HEIGHT),
            );
            mask[(y + MARGIN) * w + x + MARGIN] = image[at].a() as f32;
        }
    }
    let kernel: [f32; MARGIN * 2 + 1] = std::array::from_fn(|i| {
        let d = (i as f32 - MARGIN as f32) * 3. / MARGIN as f32;
        (-0.5 * d * d).exp()
    });
    let total: f32 = kernel.iter().sum();
    let mut tmp = vec![0.; mask.len()];
    for (width, height) in [(w, h), (h, w)] {
        for y in 0..height {
            let row = &mask[y * width..(y + 1) * width];
            for x in 0..width {
                let left = MARGIN.saturating_sub(x);
                let start = x.saturating_sub(MARGIN);
                tmp[x * height + y] = row[start..]
                    .iter()
                    .zip(&kernel[left..])
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    / total;
            }
        }
        std::mem::swap(&mut mask, &mut tmp);
    }
    let mut result = egui::ColorImage::filled([w, h], Color32::TRANSPARENT);
    for (p, a) in result.pixels.iter_mut().zip(mask) {
        *p = Color32::from_black_alpha(a.round() as u8);
    }
    result
}

impl Textures {
    pub fn paint(&self, ui: &Ui, object: Rect) {
        let unit = object.height() / MASK_HEIGHT as f32;
        let bounds = object
            .expand(unit * MARGIN as f32)
            .translate(vec2(0., 2.5 * unit));
        let alpha = if ui.visuals().dark_mode { 90 } else { 40 };
        ui.painter().image(
            self.shadow.id(),
            bounds,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::from_black_alpha(alpha),
        );
        picture(ui, &self.board, object);
    }
}

pub(super) struct Model {
    kind: Kind,
    name: &'static str,
    size: [usize; 2],
    mesh: OnceLock<Mesh>,
    textures: [OnceLock<egui::ColorImage>; 2],
}

fn sample(tex: &egui::ColorImage, x: f32, y: f32) -> Color32 {
    let x = (x - 0.5).clamp(0., (tex.width() - 1) as f32);
    let y = (y - 0.5).clamp(0., (tex.height() - 1) as f32);
    let (i, j) = (x as usize, y as usize);
    let right = (i + 1).min(tex.width() - 1);
    let row = |k| tex[(i, k)].lerp_to_gamma(tex[(right, k)], x - i as f32);
    row(j).lerp_to_gamma(row((j + 1).min(tex.height() - 1)), y - j as f32)
}

impl Model {
    pub fn get(kind: Kind) -> &'static Self {
        static CACHE: [OnceLock<Model>; 3] = [const { OnceLock::new() }; 3];
        CACHE[kind as usize].get_or_init(|| {
            let (name, size) = match kind {
                Kind::Display => ("lcd", [832, 1248]),
                Kind::One => ("one", [608, 1216]),
                Kind::Pico => ("token2", [416, 1408]),
            };
            Self {
                kind,
                name,
                size,
                mesh: OnceLock::new(),
                textures: Default::default(),
            }
        })
    }

    // Only immutable assets linked into the executable reach this decoder.
    fn unpack(file: &str) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(Cursor::new(
            include_bytes!("../assets/boards.zip").as_slice(),
        ))
        .expect("board assets");
        let mut bytes = Vec::new();
        archive
            .by_name(file)
            .expect("board part")
            .read_to_end(&mut bytes)
            .expect("board data");
        bytes
    }

    fn ink(&self, rear: bool) -> &egui::ColorImage {
        self.textures[usize::from(rear)].get_or_init(|| {
            let side = if rear { "rear" } else { "face" };
            // These are four independent material channels. Keep RGB intact
            // when the fourth channel encodes metal instead of opacity.
            egui::ColorImage::from_rgba_premultiplied(
                self.size,
                &Self::unpack(&format!("{}-{side}.rgba", self.name)),
            )
        })
    }

    fn mesh(&self) -> &Mesh {
        self.mesh.get_or_init(|| {
            let mesh = Self::unpack(self.name);
            // Skip the landing page camera. Input needs a straight-on orthographic view.
            let (header, data) = mesh.split_at(60);
            let float = |i| f32::from_le_bytes(header[i..i + 4].try_into().unwrap());
            let print_scale = vec2(float(48), float(52));
            let count = u32::from_le_bytes(header[56..].try_into().unwrap()) as usize;
            let (vertices, indices) = data.split_at(count * 10);
            let vertices = vertices.as_chunks::<10>().0;
            let mut panel = Rect::NOTHING;
            let points = vertices
                .iter()
                .map(|vertex| {
                    let p = [0, 2, 4]
                        .map(|i| f32::from(i16::from_le_bytes([vertex[i], vertex[i + 1]])) / 500.);
                    if vertex[9] == PANEL {
                        panel.extend_with(egui::pos2(p[0], p[1]));
                    }
                    p
                })
                .collect();
            let faces = indices
                .as_chunks::<6>()
                .0
                .iter()
                .map(|f| {
                    let corners =
                        [0, 2, 4].map(|i| usize::from(u16::from_le_bytes([f[i], f[i + 1]])));
                    Face {
                        corners,
                        paint: vertices[corners[0]][6..].try_into().unwrap(),
                    }
                })
                .collect();
            Mesh {
                points,
                faces,
                print_scale,
                distance: float(36),
                panel,
            }
        })
    }

    pub fn project(&self, object: Rect, point: Vec2) -> Pos2 {
        object.center() + object.size() * self.mesh().print_scale * point
    }

    pub fn panel_rect(&self, object: Rect) -> Rect {
        let panel = self.mesh().panel;
        Rect::from_two_pos(
            self.project(object, panel.min.to_vec2()),
            self.project(object, panel.max.to_vec2()),
        )
    }

    fn face(&self, rear: bool) -> egui::ColorImage {
        let angle = if rear { std::f32::consts::PI } else { 0. };
        self.draw(self.size, vec2(angle, 0.), None, 1.)
    }

    pub fn texture(&self, ctx: &egui::Context, rear: bool) -> Textures {
        let id = egui::Id::new(("board", self.size, rear));
        if let Some(t) = ctx.data(|data| data.get_temp::<Textures>(id)) {
            return t;
        }
        let image = self.face(rear);
        let tex = Textures {
            shadow: ctx.load_texture(
                "board shadow",
                silhouette(&image),
                egui::TextureOptions::LINEAR,
            ),
            board: ctx.load_texture("board", image, egui::TextureOptions::LINEAR),
        };
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    }

    pub fn render(
        &self,
        size: [usize; 2],
        angles: egui::Vec2,
        lcd: Option<&egui::ColorImage>,
    ) -> egui::ColorImage {
        self.draw(size, angles, lcd, FIT)
    }

    fn draw(
        &self,
        size: [usize; 2],
        angles: Vec2,
        lcd: Option<&egui::ColorImage>,
        fit: f32,
    ) -> egui::ColorImage {
        let (s, c) = angles.x.sin_cos();
        let (v, u) = angles.y.sin_cos();
        let [w, h] = size;
        let mut image = egui::ColorImage::filled(size, Color32::TRANSPARENT);
        let mesh = self.mesh();
        let mut extent = [0.5 / mesh.print_scale.x, -0.5 / mesh.print_scale.y];
        let display = self.kind == Kind::Display;
        let front = (!display).then(|| self.ink(false));
        let back = self.ink(true);
        let mut points: Vec<_> = mesh
            .points
            .iter()
            .map(|&[x, y, z]| {
                let z1 = c * z - s * x;
                let p = [c * x + s * z, u * y - v * z1, v * y + u * z1];
                for i in 0..2 {
                    extent[i] = extent[i].max(p[i].abs());
                }
                p
            })
            .collect();
        let scale = (w as f32 / extent[0]).min(h as f32 / extent[1]) * (fit * 0.5);
        for [x, y, _] in &mut points {
            *x = w as f32 * 0.5 + *x * scale - 0.5;
            *y = h as f32 * 0.5 - *y * scale - 0.5;
        }
        let surface = surface::Surface::project(size, &points, mesh, scale);
        let half = vec2(w as f32, h as f32) * 0.5;

        let paint = |first: usize, pixels: &mut [Color32]| {
            for (offset, pixel) in pixels.iter_mut().enumerate() {
                let index = first * w + offset;
                let Some((z, face, normal)) = surface.at(index) else {
                    continue;
                };
                let xy = vec2((index % w) as f32 + 0.5, (index / w) as f32 + 0.5) - half;
                let x = xy.x / scale;
                let y = -xy.y / scale;
                // Undo the view rotation at the visible sample, not the triangle centre.
                let z1 = u * z - v * y;
                let local = egui::pos2(c * x - s * z1, u * y + v * z);
                let base = mesh.faces[face].paint;
                if base[3] == PANEL {
                    *pixel = lcd.filter(|_| c * u > 0.).map_or(Color32::BLACK, |panel| {
                        let uv = (local - mesh.panel.left_bottom()) / mesh.panel.size();
                        sample(
                            panel,
                            uv.x * panel.width() as f32,
                            -uv.y * panel.height() as f32,
                        )
                    });
                    continue;
                }
                let rear = s * x + c * z1 < 0.;
                // Project the print only onto outward faces. A drilled wall
                // keeps its own metal even below a printed trace.
                let facing = normal[0] * s + normal[1] * v * c + normal[2] * u * c;
                let plane = surface::smooth(0.78, 0.99, if rear { -facing } else { facing });
                let tex = if rear { Some(back) } else { front };
                let ink = if plane > 0.
                    && let Some(tex) = tex
                {
                    let uv = local.to_vec2() * mesh.print_scale;
                    sample(
                        tex,
                        (0.5 + if rear { -uv.x } else { uv.x }) * tex.width() as f32,
                        (0.5 + uv.y) * tex.height() as f32,
                    )
                } else {
                    Color32::TRANSPARENT
                };
                let material = surface::Material::new(base, ink, plane);
                *pixel = surface.light(
                    index,
                    normal,
                    [x, -y, z].map(|p| p / mesh.distance),
                    material,
                    display && !rear,
                );
            }
        };
        #[cfg(target_arch = "wasm32")]
        {
            paint(0, &mut image.pixels);
            image
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let strips = if w * h < 90_000 {
                1
            } else {
                static THREADS: OnceLock<usize> = OnceLock::new();
                *THREADS.get_or_init(|| {
                    std::thread::available_parallelism().map_or(1, |n| n.get().min(4))
                })
            };
            let rows = h.div_ceil(strips);
            std::thread::scope(|scope| {
                let mut chunks = image.pixels.chunks_mut(rows * w);
                if let Some(top) = chunks.next() {
                    let paint = &paint;
                    for (i, pixels) in chunks.enumerate() {
                        scope.spawn(move || paint((i + 1) * rows, pixels));
                    }
                    paint(0, top);
                }
            });
            image
        }
    }
}
