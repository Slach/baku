//! Reconstruct the *contact line*, rather than extruding the union of touched
//! pixel rectangles. Shared by mobile thin film, receiver wetting and offline
//! cache playback. Filtering never feeds back into the conserved film state.
use crate::{mesher::FluidMesh, sequence::Surface, thin_film::ThinFilmConfig};
use glam::{Vec2, Vec3};
use std::time::Instant;

const ISO: f32 = 0.05;
const EMPTY: u32 = u32::MAX;

#[derive(Clone, Copy, Default)]
struct Vertex {
    uv: Vec2, // cell units
    id: u32,  // the back vertex immediately follows the front
    tangent: Option<Vec2>,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    height: f32,
    mask: f32,
    thickness: f32,
    slope: Vec2,
    flow: Vec2,
}

struct Film {
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    normal: Vec3,
    pitch: Vec2,
    mesh: FluidMesh,
    thickness: Vec<f32>,
    wet: Vec<f32>,
}

impl Film {
    fn vertex(&mut self, uv: Vec2, s: Sample, tangent: Option<Vec2>) -> Vertex {
        let p = self.origin + self.u * (uv.x * self.pitch.x) + self.v * (uv.y * self.pitch.y);
        let n = (self.normal - self.u * s.slope.x - self.v * s.slope.y).normalize();
        let v = self.u * s.flow.x + self.v * s.flow.y;
        let id = self.mesh.positions.len() as u32;
        // A micron of separation keeps the paired rim non-degenerate. The
        // optical/physical attributes reach exactly zero at the contact line.
        self.mesh.positions.extend([
            (p + self.normal * s.height.max(1e-6)).to_array(),
            p.to_array(),
        ]);
        self.mesh
            .normals
            .extend([n.to_array(), (-self.normal).to_array()]);
        self.mesh.velocities.extend([v.to_array(), [0.; 3]]);
        self.thickness.extend([s.thickness; 2]);
        self.wet.extend([s.mask; 2]);
        Vertex { uv, id, tangent }
    }

    fn cap(&mut self, a: u32, b: u32, c: u32) {
        self.mesh.indices.extend([a, b, c, a + 1, c + 1, b + 1]);
    }

    fn skirt(&mut self, centre: u32, a: u32, b: u32) {
        self.cap(centre, a, b);
        self.mesh.indices.extend([b, a, a + 1, b, a + 1, b + 1]);
    }

    /// A cut cell has one or two contour arcs. The two cells sharing a
    /// crossing agree on both its position and its level-set tangent.
    fn polygon(&mut self, polygon: &[Vertex], lo: Vec2, hi: Vec2) {
        let mut uv = Vec2::ZERO;
        let mut s = Sample::default();
        let weight = 1.0 / polygon.len() as f32;
        for p in polygon {
            uv += weight * p.uv;
            let i = p.id as usize;
            let [top, base] = [i, i + 1].map(|j| Vec3::from(self.mesh.positions[j]));
            s.height += weight * (top - base).dot(self.normal);
            s.thickness += weight * self.thickness[i];
            s.mask += weight * self.wet[i];
            let v = Vec3::from(self.mesh.velocities[i]);
            s.flow += weight * Vec2::new(self.u.dot(v), self.v.dot(v));
            let n = Vec3::from(self.mesh.normals[i]);
            s.slope -=
                weight * Vec2::new(self.u.dot(n), self.v.dot(n)) / n.dot(self.normal).max(1e-6);
        }
        let centre = self.vertex(uv, s, None).id;
        let mut a = polygon[polygon.len() - 1];
        for &b in polygon {
            if let (Some(ta), Some(tb)) = (a.tangent, b.tangent) {
                // Cubic Hermite arc, kept inside this cell. Near a saddle,
                // reject a fold instead of flipping a cap or crossing a seam.
                let d = b.uv - a.uv;
                let tangent = |t: Vec2| if t.dot(d) > 0.0 { t * d.length() } else { d };
                let points = [0.25, 0.5, 0.75].map(|t| {
                    let correction = (1.0 - t) * (tangent(ta) - d) - t * (tangent(tb) - d);
                    (a.uv + d * t + t * (1.0 - t) * correction).clamp(lo, hi)
                });
                let mut prev = a.uv;
                let valid = points.into_iter().chain([b.uv]).all(|p| {
                    let area = (prev - uv).perp_dot(p - uv);
                    prev = p;
                    area > 1e-8
                });
                let mut id = a.id;
                if valid {
                    for p in points {
                        let next = self.vertex(p, Sample::default(), None).id;
                        self.skirt(centre, id, next);
                        id = next;
                    }
                }
                self.skirt(centre, id, b.id);
            } else {
                self.cap(centre, a.id, b.id);
            }
            a = b;
        }
    }
}

/// A separable binomial prefilter gives the area, optical depth and
/// mask a common, continuous footprint. The dry apron closes all four
/// sides, including stains that reach the edge of a finite receiver.
fn filter(state: &[[f32; 4]], w: usize, h: usize, cutoff: f32, scale: f32) -> Vec<Vec3> {
    let stride = w + 2;
    let mut field = vec![Vec3::ZERO; stride * (h + 2)];
    let mut row = vec![Vec3::ZERO; w + 4];
    for (y, cells) in state.chunks_exact(w).enumerate() {
        for (slot, &[height, _, _, mask]) in row[2..].iter_mut().zip(cells) {
            let mask = mask.clamp(0., 1.);
            let signal = if height > cutoff || mask > 0.02 {
                // Optical residue is independent of mobile liquid. Compress
                // dynamic range so a thin rivulet can still form an island.
                0.4 + 0.6 * mask.max(height / 0.00045).min(1.).sqrt()
            } else {
                0.
            };
            *slot = Vec3::new(signal, (height * scale).max(mask * 0.00042), mask);
        }
        for (x, p) in row.windows(5).enumerate() {
            field[(y + 1) * stride + x + 1] =
                (p[0] + 4. * p[1] + 6. * p[2] + 4. * p[3] + p[4]) / 16.;
        }
    }
    // Only retain two preceding rows, not a second atlas.
    let mut older = vec![Vec3::ZERO; w];
    let mut old = older.clone();
    for y in 1..=h {
        for x in 0..w {
            let i = y * stride + x + 1;
            let next = field[i + stride];
            let after = if y < h {
                field[i + 2 * stride]
            } else {
                Vec3::ZERO
            };
            let here = field[i];
            field[i] = (older[x] + 4. * old[x] + 6. * here + 4. * next + after) / 16.;
            older[x] = old[x];
            old[x] = here;
        }
    }
    field
}

fn feather(x: f32) -> f32 {
    let t = ((x - ISO) / 0.07).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl ThinFilmConfig {
    pub(crate) fn surface(&self, state: &[[f32; 4]], cutoff: f32, scale: f32) -> Surface {
        if self.capillary.is_some() {
            return crate::capillary::surface(self, state, cutoff, scale, None);
        }
        let started = Instant::now();
        let [w, h] = self.resolution.map(|v| v as usize);
        let stride = w + 2;
        let (du, dv) = self.cell_size();
        let mut film = Film {
            origin: self.origin.into(),
            u: Vec3::from(self.tangent_u)
                .try_normalize()
                .unwrap_or(Vec3::X),
            v: Vec3::from(self.tangent_v)
                .try_normalize()
                .unwrap_or(Vec3::Z),
            normal: self.normal().into(),
            pitch: Vec2::new(du, dv),
            mesh: FluidMesh::default(),
            thickness: vec![],
            wet: vec![],
        };
        if state.iter().any(|v| v[0] > cutoff || v[3] > 0.02) {
            let field = filter(state, w, h, cutoff, scale.max(0.1));
            let point = |i: usize| {
                (Vec2::new((i % stride) as f32, (i / stride) as f32) - 0.5)
                    .clamp(Vec2::ZERO, Vec2::new(w as f32, h as f32))
            };
            let grad = |i: usize, channel: usize| {
                let value = |j: usize| field[j][channel];
                Vec2::new(
                    value(i + usize::from(i % stride + 1 < stride))
                        - value(i - usize::from(!i.is_multiple_of(stride))),
                    value((i + stride).min(field.len() - 1)) - value(i.saturating_sub(stride)),
                ) * 0.5
            };
            // One slot per grid sample and per +U/+V edge. Marching
            // squares never duplicates a crossing along a cell boundary.
            let mut slots = vec![[EMPTY; 3]; field.len()];
            let mut corner = |film: &mut Film, i: usize, dir: usize| {
                let uv = point(i);
                let id = &mut slots[i][dir];
                if dir == 0 {
                    if *id == EMPTY {
                        let [height, qu, qv, mask] = state[(i / stride - 1) * w + i % stride - 1];
                        let f = field[i];
                        let fade = feather(f.x);
                        let s = Sample {
                            height: f.y * fade,
                            thickness: height,
                            mask: mask.max(f.z).clamp(0., 1.) * fade,
                            slope: grad(i, 1) / film.pitch,
                            flow: Vec2::new(qu, qv) / height.max(1e-5),
                        };
                        *id = film.vertex(uv, s, None).id;
                    }
                    Vertex {
                        uv,
                        id: *id,
                        tangent: None,
                    }
                } else {
                    let j = i + if dir == 1 { 1 } else { stride };
                    let t = ((ISO - field[i].x) / (field[j].x - field[i].x)).clamp(0.01, 0.99);
                    let p = uv.lerp(point(j), t);
                    let n = grad(i, 0).lerp(grad(j, 0), t);
                    let tangent = Some(Vec2::new(n.y, -n.x).normalize_or_zero());
                    if *id == EMPTY {
                        *id = film.vertex(p, Sample::default(), tangent).id;
                    }
                    Vertex {
                        uv: p,
                        id: *id,
                        tangent,
                    }
                }
            };
            for y in 0..=h {
                for x in 0..=w {
                    let i = y * stride + x;
                    let ids = [i, i + 1, i + 1 + stride, i + stride];
                    let s = ids.map(|j| field[j].x - ISO);
                    let inside = s.map(|v| v > 0.);
                    if !inside.contains(&true) {
                        continue;
                    }
                    film.mesh.active_cells += 1;
                    if !inside.contains(&false) {
                        let [a, b, c, d] = ids.map(|j| corner(&mut film, j, 0).id);
                        film.cap(a, b, c);
                        film.cap(a, c, d);
                        continue;
                    }
                    let lo = point(i);
                    let hi = point(ids[2]);
                    let mut polygon = [Vertex::default(); 8];
                    let mut n = 0;
                    let edges = [(i, 1), (i + 1, 2), (i + stride, 1), (i, 2)];
                    for j in 0..4 {
                        if inside[j] {
                            polygon[n] = corner(&mut film, ids[j], 0);
                            n += 1;
                        }
                        if inside[j] != inside[(j + 1) % 4] {
                            polygon[n] = corner(&mut film, edges[j].0, edges[j].1);
                            n += 1;
                        }
                    }
                    // Bilinear asymptotic decider: split a dry saddle into
                    // two independent caps; touching at one point isn't a bridge.
                    let split = n == 6
                        && if inside[0] {
                            s[0] * s[2] <= s[1] * s[3]
                        } else {
                            s[1] * s[3] <= s[0] * s[2]
                        };
                    if split {
                        if inside[0] {
                            polygon[..n].rotate_right(1);
                        }
                        film.polygon(&polygon[..3], lo, hi);
                        film.polygon(&polygon[3..6], lo, hi);
                    } else {
                        film.polygon(&polygon[..n], lo, hi);
                    }
                }
            }
        }
        film.mesh.extract_ms = started.elapsed().as_secs_f64() * 1000.;
        Surface {
            mesh: film.mesh,
            scalars: vec![("thickness", film.thickness), ("wet_mask", film.wet)],
        }
    }
}
