// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Light the exposed surface once, even where the PCB stack and components overlap.
use super::*;

#[derive(Clone, Copy)]
struct Hit {
    z: f32,
    face: u32,
}

pub(super) struct Surface {
    depth: Vec<Hit>,
    normals: Vec<Point>,
    width: usize,
    scale: f32,
}

impl Surface {
    pub fn project([w, h]: [usize; 2], points: &[Point], mesh: &Mesh, scale: f32) -> Self {
        let mut depth = vec![
            Hit {
                z: f32::NEG_INFINITY,
                face: 0
            };
            w * h
        ];
        let mut normals = vec![[0.; 3]; mesh.faces.len()];
        for (face, f) in mesh.faces.iter().enumerate() {
            let [[x, y, z], [x1, y1, z1], [x2, y2, z2]] = f.corners.map(|i| points[i]);
            let (dx, dy, dz, ex, ey, ez) = (x1 - x, y1 - y, z1 - z, x2 - x, y2 - y, z2 - z);
            let det = dx * ey - dy * ex;
            if det.abs() < 0.015 {
                continue;
            }
            let bounds = |a: f32, b: f32, c: f32, max: usize| {
                a.min(b).min(c).ceil() as usize..=(a.max(b).max(c) as usize).min(max - 1)
            };
            let xs = bounds(x, x1, x2, w);
            let nx = (dy * ez - dz * ey) * scale;
            let ny = (dz * ex - dx * ez) * scale;
            let inv = det.signum() / (nx * nx + ny * ny + det * det).sqrt();
            normals[face] = [nx * inv, ny * inv, det * inv];
            let recip = det.recip();
            for j in bounds(y, y1, y2, h) {
                let py = j as f32 - y;
                for i in xs.clone() {
                    let px = i as f32 - x;
                    let u = (px * ey - py * ex) * recip;
                    let v = (py * dx - px * dy) * recip;
                    if u < -0.00001 || v < -0.00001 || u + v > 1.00001 {
                        continue;
                    }
                    let hit = &mut depth[j * w + i];
                    let z = z + u * dz + v * ez;
                    if z >= hit.z {
                        *hit = Hit {
                            z,
                            face: face as u32,
                        };
                    }
                }
            }
        }
        Self {
            depth,
            normals,
            width: w,
            scale,
        }
    }

    pub fn at(&self, index: usize) -> Option<(f32, usize, Point)> {
        let hit = self.depth[index];
        hit.z
            .is_finite()
            .then(|| (hit.z, hit.face as usize, self.normals[hit.face as usize]))
    }

    // Sample toward the upper-left softbox in millimetres. Subtract the slope
    // of this triangle so an inclined board does not cast a shadow on itself.
    fn shade(&self, index: usize, [nx, ny, nz]: Point) -> f32 {
        if nz < 0.28 {
            return 1.;
        }
        let z = self.depth[index].z;
        let sample = |x: f32, y: f32| {
            let dx = (self.scale * x).round() as isize;
            let dy = (self.scale * y).round() as isize;
            if (index % self.width).wrapping_add_signed(dx) >= self.width {
                return 0.;
            }
            let i = index.wrapping_add_signed(dx + dy * self.width as isize);
            let Some(p) = self.depth.get(i) else {
                return 0.;
            };
            let gap = p.z - z + (nx * dx as f32 + ny * dy as f32) / (self.scale * nz);
            ((gap - 0.035 - 0.40 * x.abs()) / (0.25 + 0.6 * x.abs())).clamp(0., 1.)
        };
        1. - 0.18 * sample(-0.15, -0.10)
            - 0.115 * sample(-0.46, -0.31)
            - 0.055 * sample(-1.1, -0.7)
            - 0.07 * sample(0.16, 0.12)
    }

    pub fn light(
        &self,
        index: usize,
        normal: Point,
        xy: Vec2,
        base: [u8; 4],
        ink: Color32,
        glass: bool,
    ) -> Color32 {
        let [nx, ny, nz] = normal;
        let mix = (base[3] as f32 - 130.).max(0.) / 125.;
        let coverage = mix * ink.a() as f32 / 255.;
        let [r, g, b] = [0, 1, 2].map(|i| (1. - coverage) * base[i] as f32 + mix * ink[i] as f32);
        // The foil is one material across the pad, even under a bright ink texel.
        let gold = matches!(base, [240, 187, 89, _] | [241, 197, 109, _]);
        let silver =
            base[0] >= 156 && base[1].abs_diff(base[0]) < 14 && base[2] >= base[1] && base[0] < 230;
        let metal = if gold {
            1.
        } else if silver {
            0.72
        } else {
            0.
        };
        let key = (-0.62 * nx - 0.48 * ny + 0.62 * nz).max(0.);
        let fill = (0.44 * nx + 0.78 * ny + 0.44 * nz).max(0.);
        let diffuse = (0.31 + 0.81 * key + 0.37 * fill).sqrt();
        let rim = (1. - nz) * (1. - nz);
        let shade = self.shade(index, normal);
        let reflection = 2. * nz * (nx + 0.35 * ny) + xy.x + 0.35 * xy.y;
        let box_light = |angle: f32, width: f32| {
            let d = ((angle - reflection).abs() / width).min(1.);
            1. - d * d * (3. - 2. * d)
        };
        let shine = box_light(-0.46, 0.46) + 0.88 * box_light(0.29, 0.27);
        let spec = (if glass { 26. } else { 6. }) * shine + 24. * rim;
        let gain = diffuse * (1. - metal * 0.20) + metal * shine * 0.38;
        let channel = |x: f32| {
            let color = shade * (x * gain + spec + shine * metal * 11.);
            (color - 0.8 * (color - 239.).max(0.)) as u8
        };
        Color32::from_rgb(channel(r), channel(g), channel(b))
    }
}
