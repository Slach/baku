use anyhow::{Context, Result, ensure};
use ba_hair_gpu::{Contact, Edge, Triangle, closest_triangle, swept_triangle};
use glam::Vec3;
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Deserialize)]
struct Shape {
    count: usize,
    tri: usize,
    id: String,
}
#[derive(Deserialize)]
struct Layout {
    shapes: Vec<Shape>,
    frames: Vec<Vec<[f32; 16]>>,
}
pub struct Wardrobe {
    layout: Layout,
    indices: Vec<Vec<[u32; 3]>>,
    dir: std::path::PathBuf,
}
pub struct Geometry {
    points: Vec<Vec<Vec3>>,
}
pub fn read<T: bytemuck::Pod>(path: &Path) -> Result<Vec<T>> {
    let data = fs::read(path).with_context(|| path.display().to_string())?;
    ensure!(data.len().is_multiple_of(size_of::<T>()), "truncated array");
    Ok(data
        .chunks_exact(size_of::<T>())
        .map(bytemuck::pod_read_unaligned)
        .collect())
}
const STEP: f32 = 0.006;
const W: i32 = 144;
const H: i32 = 136;
impl Wardrobe {
    pub fn open(folder: &Path) -> Result<Self> {
        let layout: Layout = serde_json::from_slice(&fs::read(folder.join("meshes.json"))?)?;
        let mut indices = vec![];
        for (j, shape) in layout.shapes.iter().enumerate() {
            let faces = read::<[u32; 3]>(&folder.join(format!("{j}-top.bin")))?;
            ensure!(
                faces.len() == shape.tri
                    && faces.iter().flatten().all(|&i| (i as usize) < shape.count),
                "bad triangle stream"
            );
            indices.push(faces);
        }
        Ok(Self {
            layout,
            indices,
            dir: folder.to_path_buf(),
        })
    }
    pub fn geometry(&self, f: usize) -> Result<Geometry> {
        let mut points = vec![];
        let row = self.layout.frames.get(f).context("missing pose")?;
        ensure!(row.len() == self.layout.shapes.len(), "missing object");
        for (j, mat) in row.iter().enumerate() {
            let vertices = read::<[f32; 3]>(&self.dir.join(format!("{j}-{}.bin", f + 1)))?;
            ensure!(
                vertices.len() == self.layout.shapes[j].count,
                "changed mesh"
            );
            let p: Vec<Vec3> = vertices
                .into_iter()
                .map(|[x, y, z]| {
                    let row = |i: usize| mat[i] * x + mat[i + 1] * y + mat[i + 2] * z + mat[i + 3];
                    Vec3::new(row(0), row(4), row(8))
                })
                .collect();
            ensure!(p.iter().all(|x| x.is_finite()), "invalid mesh");
            points.push(p);
        }
        Ok(Geometry { points })
    }
    pub fn interval(&self, prev: &Geometry, next: &Geometry, center: Vec3) -> Mesh {
        let mut surface = Mesh {
            center,
            faces: Vec::new(),
            cells: (0..W * H)
                .map(|_| Bin {
                    hi: -10000.,
                    indices: vec![],
                })
                .collect(),
        };
        for (j, topology) in self.indices.iter().enumerate() {
            let skin = self.layout.shapes[j].id == "Body";
            for indices in topology {
                let t = indices.map(|k| next.points[j][k as usize]);
                let from = indices.map(|k| prev.points[j][k as usize]);
                let max = t[0]
                    .max(t[1])
                    .max(t[2])
                    .max(from[0])
                    .max(from[1])
                    .max(from[2]);
                let min = t[0]
                    .min(t[1])
                    .min(t[2])
                    .min(from[0])
                    .min(from[1])
                    .min(from[2]);
                if max.z < center.z - 0.6 || max.y < center.y - 0.15 || min.z > center.z + 0.2 {
                    continue;
                }
                let index = surface.faces.len() as u32;
                let Some([x0, x1, z0, z1]) = surface.range(min, max) else {
                    continue;
                };
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                surface.faces.push(Face {
                    t,
                    from,
                    min,
                    max,
                    normal,
                    skin,
                });
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let c = &mut surface.cells[(z * W + x) as usize];
                        c.hi = c.hi.max(max.y);
                        c.indices.push(index);
                    }
                }
            }
        }
        surface
    }
}
struct Face {
    t: [Vec3; 3],
    from: [Vec3; 3],
    min: Vec3,
    max: Vec3,
    normal: Vec3,
    skin: bool,
}
struct Bin {
    hi: f32,
    indices: Vec<u32>,
}
pub struct Mesh {
    center: Vec3,
    faces: Vec<Face>,
    cells: Vec<Bin>,
}
#[derive(Clone, Copy, Debug)]
pub struct Distance {
    pub gap: f32,
    pub normal: Vec3,
    pub skin: bool,
    pub point: Vec3,
}
impl Mesh {
    fn range(&self, lo: Vec3, hi: Vec3) -> Option<[i32; 4]> {
        let bin = |p: Vec3| {
            (
                ((p.x - self.center.x) / STEP + 72.).floor() as i32,
                ((p.z - self.center.z) / STEP + 101.).floor() as i32,
            )
        };
        let (x, z) = bin(lo);
        let (a, b) = bin(hi);
        if a < 0 || b < 0 || x >= W || z >= H {
            return None;
        }
        Some([x.max(0), a.min(W - 1), z.max(0), b.min(H - 1)])
    }
    /// Closest point in the selected skin/garment feature band; no grid
    /// interpolation. Select the posterior side before testing signed gap.
    pub fn nearest(&self, p: Vec3, band: f32, cloth_only: bool) -> Option<Distance> {
        let [x0, x1, z0, z1] = self.range(p - Vec3::splat(band), p + Vec3::splat(band))?;
        let mut best = band * band;
        let mut result = None;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let c = &self.cells[(z * W + x) as usize];
                if c.hi + band < p.y {
                    continue;
                }
                for &i in &c.indices {
                    let f = &self.faces[i as usize];
                    if (cloth_only && f.skin)
                        || f.max.y + band < p.y
                        || f.min.y - band > p.y
                        || f.normal.y.abs() < 0.001
                    {
                        continue;
                    }
                    let b = (p - p.clamp(f.min, f.max)).length_squared();
                    if b >= best {
                        continue;
                    }
                    let q = closest_triangle(p.as_dvec3(), f.t.map(|v| v.as_dvec3())).as_vec3();
                    let d = p - q;
                    let l = d.length_squared();
                    if l < best {
                        let n = f.normal * f.normal.y.signum();
                        let sign = if n.dot(d) < 0. { -1. } else { 1. };
                        best = l;
                        result = Some(Distance {
                            gap: sign * l.sqrt(),
                            normal: d.try_normalize().map_or(n, |u| sign * u),
                            skin: f.skin,
                            point: q,
                        });
                    }
                }
            }
        }
        result
    }
    /// Conservative AABB and separating-plane tests followed by a double-
    /// precision Lipschitz subdivision for ambiguous moving edge/face pairs.
    /// Counts every tested child edge once even if two shared faces touch it.
    pub fn sweep(&self, previous: [Vec3; 2], current: [Vec3; 2], radius: f32) -> (Contact, bool) {
        let low =
            previous[0].min(previous[1]).min(current[0]).min(current[1]) - Vec3::splat(radius);
        let high =
            previous[0].max(previous[1]).max(current[0]).max(current[1]) + Vec3::splat(radius);
        let Some([x0, x1, z0, z1]) = self.range(low, high) else {
            return (Contact::Clear, false);
        };
        let mut touches = None;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let c = &self.cells[(z * W + x) as usize];
                if c.hi < low.y {
                    continue;
                }
                for &i in &c.indices {
                    let f = &self.faces[i as usize];
                    if f.max.cmplt(low).any() || f.min.cmpgt(high).any() {
                        continue;
                    }
                    let n = f.normal;
                    let a = n.dot(current[0] - f.t[0]);
                    let b = n.dot(current[1] - f.t[0]);
                    if a.min(b) > radius || a.max(b) < -radius {
                        let sign = a.signum();
                        let lowest = n.dot(previous[0]) * sign;
                        let other = n.dot(previous[1]) * sign;
                        let k = lowest.min(other) - radius - 2.0e-6;
                        if f.from.iter().all(|p| n.dot(*p) * sign < k) {
                            continue;
                        }
                    }
                    let to64 = |p: Vec3| p.as_dvec3();
                    let e: [Edge; 2] = [previous.map(to64), current.map(to64)];
                    let face: [Triangle; 2] = [f.from.map(to64), f.t.map(to64)];
                    match swept_triangle(e, face, radius as f64) {
                        Contact::Clear => {}
                        Contact::Hit => return (Contact::Hit, f.skin),
                        Contact::Unresolved => touches = Some(f.skin),
                    }
                }
            }
        }
        if let Some(skin) = touches {
            (Contact::Unresolved, skin)
        } else {
            (Contact::Clear, false)
        }
    }
}

impl Mesh {
    /// Exact signed distance to the locally visible, oriented triangle.
    /// Folded/open cloth is one-sided in this rear chart. The signed
    /// separation, not a vertical padding, controls contact.
    pub fn plane(&self, p: Vec3, pad: f32) -> Option<(f32, Vec3)> {
        let [x, _, z, _] = self.range(p, p)?;
        let bin = &self.cells[(z * W + x) as usize];
        if bin.hi + pad * 4. < p.y {
            return None;
        }
        let mut h = -1e4;
        let mut normal = Vec3::ZERO;
        for &i in &bin.indices {
            let f = &self.faces[i as usize];
            if f.max.y <= h
                || f.max.y + pad * 4. < p.y
                || f.min.x > p.x
                || f.max.x < p.x
                || f.min.z > p.z
                || f.max.z < p.z
            {
                continue;
            }
            let a = f.t[0];
            let b = f.t[1] - a;
            let c = f.t[2] - a;
            let det = b.x * c.z - c.x * b.z;
            if det.abs() < 1e-14 {
                continue;
            }
            let rel = p - a;
            let u = (rel.x * c.z - c.x * rel.z) / det;
            let v = (b.x * rel.z - rel.x * b.z) / det;
            if u < -1e-5 || v < -1e-5 || u + v > 1.00001 {
                continue;
            }
            let y = a.y + b.y * u + c.y * v;
            if y > h {
                h = y;
                normal = f.normal * f.normal.y.signum();
            }
        }
        if h < -500. {
            return None;
        }
        let gap = (p.y - h) * normal.y;
        if gap >= pad {
            return None;
        }
        Some((gap, normal))
    }
    /// Rotate the material edge to the closest feasible direction on its
    /// fixed-length sphere. Keep the tangential component free to slide.
    pub fn slide(&self, start: Vec3, want: Vec3, pad: f32) -> Vec3 {
        let length = want.length();
        let mut dir = want / length;
        for _ in 0..5 {
            let mut violation = 0.;
            let mut n = Vec3::ZERO;
            for t in [1., 0.75, 0.5, 0.25] {
                if let Some((gap, normal)) = self.plane(start + dir * (length * t), pad) {
                    let change = (pad - gap) / (length * t);
                    if change > violation {
                        violation = change;
                        n = normal;
                    }
                }
            }
            if violation <= 1e-6 {
                break;
            }
            let axial = dir.dot(n);
            let bound = (axial + violation + 0.00002).clamp(-1., 1.);
            let tangent = dir - axial * n;
            if tangent.length_squared() < 1e-15 {
                break;
            }
            dir = bound * n + (1. - bound * bound).sqrt() * tangent.normalize();
        }
        dir * length
    }
}
