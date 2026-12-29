// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

mod surface;
use std::io::{Cursor, Read};
use std::sync::OnceLock;

type Point = [f32; 3];

struct Face {
    corners: [usize; 3],
    paint: [u8; 4],
}
struct Mesh {
    points: Vec<Point>,
    faces: Vec<Face>,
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
    scale: f32,
}

fn sample(tex: &egui::ColorImage, x: f32, y: f32) -> Color32 {
    let x = (x - 0.5).clamp(0., (tex.width() - 1) as f32);
    let y = (y - 0.5).clamp(0., (tex.height() - 1) as f32);
    let (i, j) = (x as usize, y as usize);
    let right = (i + 1).min(tex.width() - 1);
    let row = |k| tex[(i, k)].lerp_to_gamma(tex[(right, k)], x - i as f32);
    row(j).lerp_to_gamma(row((j + 1).min(tex.height() - 1)), y - j as f32)
}

// The PCB mesh extrudes each laminate separately. A plated through-hole
// also has a full-height barrel exactly on those walls. Keep only the outer
// wall where it spans the others, before projecting into floating-point depth.
fn exposed(vertices: &[[i16; 3]], faces: &mut Vec<Face>) {
    let wall = |f: &Face| {
        let mut xy = f.corners.map(|i| [vertices[i][0], vertices[i][1]]);
        xy.sort_unstable();
        if xy[0] == xy[2] || (xy[0] != xy[1] && xy[1] != xy[2]) {
            return None;
        }
        let mut z = f.corners.map(|i| vertices[i][2]);
        z.sort_unstable();
        Some(([xy[0], xy[2]], (z[0], z[2])))
    };
    let mut spans = std::collections::HashMap::new();
    for (edge, span) in faces.iter().filter_map(wall) {
        spans.entry(edge).or_insert_with(Vec::new).push(span);
    }
    faces.retain(|f| {
        wall(f).is_none_or(|(edge, (low, high))| {
            !spans[&edge]
                .iter()
                .any(|&(a, b)| a <= low && high <= b && (a < low || high < b))
        })
    });
}

impl Model {
    pub fn get(kind: Kind) -> &'static Self {
        static CACHE: [OnceLock<Model>; 3] = [const { OnceLock::new() }; 3];
        CACHE[kind as usize].get_or_init(|| {
            let (name, size, scale) = match kind {
                Kind::Display => ("lcd", [728, 1050], 14.),
                Kind::One => ("one", [532, 1008], 28.),
                Kind::Pico => ("pico", [416, 1376], 32.),
            };
            Self {
                kind,
                name,
                size,
                scale,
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
            let suffix = if rear { "Back" } else { "" };
            egui::ColorImage::from_rgba_unmultiplied(
                self.size,
                &Self::unpack(&format!("{}{suffix}.rgba", self.name)),
            )
        })
    }

    fn mesh(&self) -> &Mesh {
        self.mesh.get_or_init(|| {
            let mesh = Self::unpack(self.name);
            let count = u32::from_le_bytes(mesh[..4].try_into().unwrap()) as usize;
            let (vertices, faces) = mesh[8..].split_at(6 * count);
            let word = |a: &[u8]| u16::from_le_bytes([a[0], a[1]]);
            let vertices: Vec<_> = vertices
                .as_chunks::<6>()
                .0
                .iter()
                .map(|p| [0, 2, 4].map(|i| word(&p[i..]) as i16))
                .collect();
            let mut faces = faces
                .as_chunks::<10>()
                .0
                .iter()
                .map(|f| Face {
                    corners: [0, 2, 4].map(|i| usize::from(word(&f[i..]))),
                    paint: f[6..].try_into().unwrap(),
                })
                .collect();
            exposed(&vertices, &mut faces);
            let points = vertices
                .into_iter()
                .map(|p| p.map(|x| f32::from(x) / 500.))
                .collect();
            Mesh { points, faces }
        })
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
        self.draw(size, angles, lcd, 0.94)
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
        // The LCD board's rear surface lies at z = 0. Split the artwork inside
        // the display carrier (mm), clear of the PCB and its cable cutouts.
        let split_z = match self.kind {
            Kind::Display => (1.23 + 4.18) * 0.5,
            Kind::One | Kind::Pico => 0.,
        };
        let [w, h] = size;
        let mut image = egui::ColorImage::filled(size, Color32::TRANSPARENT);
        let mut extent = self.size.map(|n| n as f32 / (2. * self.scale));
        let mesh = self.mesh();
        let textures = [self.ink(false), self.ink(true)];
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
        let light_scale = 1. / (scale * self.size[1] as f32 / self.scale);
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
                let rear = s * x + c * z1 < split_z;
                let tex = textures[usize::from(rear)];
                let tx = (c * x - s * z1) * if rear { -self.scale } else { self.scale }
                    + tex.width() as f32 * 0.5;
                let ty = tex.height() as f32 * 0.5 - (u * y + v * z) * self.scale;
                let mut base = mesh.faces[face].paint;
                // The silkscreen spans the fine tracks beneath the solder mask.
                if matches!(base, [11, 77, 183, _] | [35, 36, 38, _]) {
                    base[3] = 255;
                }
                let glass = !rear && self.kind == Kind::Display;
                if glass
                    && c * u > 0.
                    && base[3] > 130
                    && (62.0..666.).contains(&tx)
                    && (80.0..887.).contains(&ty)
                {
                    *pixel = lcd.map_or(Color32::BLACK, |panel| {
                        sample(
                            panel,
                            (tx - 62.) * panel.width() as f32 / 604.,
                            (ty - 80.) * panel.height() as f32 / 807.,
                        )
                    });
                    continue;
                }
                let ink = if base[3] <= 130 {
                    Color32::TRANSPARENT
                } else {
                    sample(tex, tx, ty)
                };
                *pixel = surface.light(index, normal, xy * light_scale, base, ink, glass);
            }
        };
        let strips = if w * h < 90_000 {
            1
        } else {
            static THREADS: OnceLock<usize> = OnceLock::new();
            *THREADS
                .get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(4)))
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
