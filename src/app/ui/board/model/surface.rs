// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Light the exposed surface once, even where the PCB stack and components overlap.
use super::*;

pub(super) fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) struct Material {
    rgb: [f32; 3],
    metal: f32,
    coverage: f32,
}

impl Material {
    pub fn new(base: [u8; 4], ink: Color32, plane: f32) -> Self {
        // The mesh stores metallic / 2. The face maps store 1 - metallic / 2
        // so an unused texel can still be zero.
        let a = ink.a() as f32 / 255.;
        let coverage = plane * smooth(0.05, 0.49, a);
        let mix = |x: f32, y: f32| x + coverage * (y - x);
        Self {
            rgb: [0, 1, 2].map(|i| mix(base[i] as f32, ink[i] as f32)),
            coverage,
            metal: mix(base[3] as f32 / 127., (2. - 2. * a).min(1.)),
        }
    }
}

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
        eye: Point,
        material: Material,
        glass: bool,
    ) -> Color32 {
        let [nx, ny, nz] = normal;
        let Material {
            rgb: [r, g, b],
            metal,
            coverage,
        } = material;
        let [x, y, z] = eye;
        let normalize = |[a, b, c]: Point| {
            let len = (a * a + b * b + c * c).sqrt();
            [a / len, b / len, c / len]
        };
        let [vx, vy, vz] = normalize([-x, -y, 1. - z]);
        let dot = (vx * nx + vy * ny + vz * nz).clamp(0., 1.);
        let rim = (1. - dot) * (1. - dot);
        let ry = 2. * dot * ny - vy;
        let [sx, sy, sz] = normalize([
            2. * dot * nx - vx + 3. * x,
            ry + 3. * y,
            2. * dot * nz - vz + 3. * z,
        ]);

        // The studio lights from landing's motion.js, in screen coordinates (+Y down).
        let key =
            ((-nx - 0.62 * ny + 0.8 * nz) / (1.0_f32 + 0.62 * 0.62 + 0.8 * 0.8).sqrt()).max(0.);
        let fill = ((0.58 * nx + 0.92 * ny + 0.48 * nz)
            / (0.58_f32 * 0.58 + 0.92 * 0.92 + 0.48 * 0.48).sqrt())
        .max(0.);
        let diffuse = (0.41 + 0.75 * key + 0.5 * fill).sqrt() * (1. - 0.2 * metal);
        let reflection = sx - 0.26 * sy;
        let stripe = 1. - smooth(0.03, 0.32, (reflection + 0.69).abs());
        let softbox = 1. - smooth(0.015, 0.35, (reflection + 0.22 * sz - 0.39).abs());
        let shine = stripe + softbox * smooth(-0.65, 0.25, sz);
        let spec = shine * (0.075 + 0.35 * metal * metal) + 0.14 * rim;
        let shade = 1. - coverage * (1. - self.shade(index, normal));
        let glare = if glass {
            0.15 * 255. * smooth(0.14, 0.52, ry) * (1. - smooth(0.02, 0.17, (vx + 0.025).abs()))
        } else {
            0.
        };
        let blue = (b - r).max(0.);
        let channel = |value: f32, tint: f32| {
            let finish =
                value * diffuse + tint * blue + (255. + (value - 255.) * 0.65 * metal) * spec;
            let color = finish - 0.75 * (finish - 0.89 * 255.).max(0.);
            (color * shade + glare) as u8
        };
        Color32::from_rgb(channel(r, 0.005), channel(g, 0.045), channel(b, 0.06))
    }
}
