//! Receiver coordinates live in the collider's bind space. Keep the old
//! +/-axis representation for boxes so V3 manifests reserialize identically.
use super::{Chart, Face, GpuChart};
use crate::{
    DomainConfig, FluidError, FluidResult,
    collider::{Collider, ColliderShape, TriangleMeshData},
};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub(super) const MAX_CELLS: usize = 4_194_304;
pub(super) const MAX_CHARTS: usize = u16::MAX as usize;
const PITCH: f32 = 0.0065;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) enum Layout {
    Plane {
        origin: [f32; 3],
        size: [f32; 2],
    },
    Triangle,
    Mantle,
    Disk {
        top: bool,
    },
    #[serde(untagged)]
    Box(Face),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Patch {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub size: Vec2,
    // Fraction of the longest edge under the third triangle vertex.
    pub tip: f32,
}

fn tangent(n: Vec3) -> Vec3 {
    let axis = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
    axis.cross(n).normalize()
}

// Project the physical domain onto the outward half-space. Translation
// extrema occur at keys. For spinning planes enclose the sweep about the
// pivot rather than missing the positions between two widely spaced keys.
fn plane(c: &Collider, d: &DomainConfig, normal: Vec3, offset: f32) -> Option<Layout> {
    let n = normal.normalize();
    let u = tangent(n);
    let v = n.cross(u);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut radius = 0.0_f32;
    let spinning = c
        .keyframes
        .windows(2)
        .any(|w| w[0].rotation != w[1].rotation);
    let keys = c.keyframes.iter().map(|k| f64::from(k.frame)).chain([0.]);
    for time in keys {
        let pose = c.pose(time, d.frame_dt());
        for corner in 0..8 {
            let p = Vec3::from(std::array::from_fn(|a| {
                if corner & (1 << a) == 0 {
                    d.domain_min[a]
                } else {
                    d.domain_max[a]
                }
            }));
            let p = pose.local(p);
            radius = radius.max((p - pose.pivot).length());
            let coords = Vec3::new(p.dot(u), p.dot(v), p.dot(n));
            lo = lo.min(coords);
            hi = hi.max(coords);
        }
    }
    if spinning {
        let p = c.pose(0., d.frame_dt()).pivot;
        let centre = Vec3::new(p.dot(u), p.dot(v), p.dot(n));
        lo = centre - radius;
        hi = centre + radius;
    }
    if lo.z > offset + 1e-5 || hi.z < offset - 1e-5 {
        return None;
    }
    Some(Layout::Plane {
        origin: (u * lo.x + v * lo.y + n * offset).to_array(),
        size: (hi - lo).truncate().to_array(),
    })
}

fn triangle(c: &Collider) -> Option<[Vec3; 3]> {
    let ColliderShape::TriangleMesh(m) = &c.shape else {
        return None;
    };
    let [a, b, c] = m.vertices.as_slice() else {
        return None;
    };
    Some([*a, *b, *c].map(Vec3::from))
}

impl Chart {
    pub(super) fn patch(&self) -> FluidResult<Patch> {
        use ColliderShape as S;
        let bad =
            || FluidError::InvalidConfig(format!("invalid wetting chart on '{}'", self.owner.id));
        let (origin, u, v, size, tip) = match (&self.owner.shape, self.face) {
            (
                S::Box {
                    center,
                    half_extents,
                },
                Layout::Box(face),
            ) => {
                let (u, v) = face.basis();
                let h = Vec3::from(*half_extents);
                let origin = Vec3::from(*center) + (u.cross(v) - u - v) * h;
                (
                    origin,
                    u,
                    v,
                    2. * Vec2::new(u.abs().dot(h), v.abs().dot(h)),
                    0.,
                )
            }
            (S::Plane { normal, .. }, Layout::Plane { origin, size }) => {
                let n = Vec3::from(*normal).normalize();
                let u = tangent(n);
                (origin.into(), u, n.cross(u), size.into(), 0.)
            }
            (S::TriangleMesh(_), Layout::Triangle) => {
                let [a, b, c] = triangle(&self.owner).ok_or_else(bad)?;
                let u = (b - a).normalize();
                let v = u.cross(c - a).normalize().cross(u);
                let w = (b - a).length();
                (a, u, v, Vec2::new(w, v.dot(c - a)), u.dot(c - a) / w)
            }
            (
                S::Cylinder {
                    center,
                    radius,
                    half_height,
                },
                Layout::Disk { top },
            ) => {
                let u = Vec3::X;
                let v = if top { Vec3::Y } else { Vec3::NEG_Y };
                let o = Vec3::from(*center) + u.cross(v) * *half_height - (u + v) * *radius;
                (o, u, v, Vec2::splat(*radius * 2.), 0.)
            }
            (S::Sphere { center, radius }, Layout::Mantle) => (
                Vec3::from(*center),
                Vec3::X,
                Vec3::Z,
                Vec2::new(TAU * radius, PI * radius),
                0.,
            ),
            (S::Capsule { a, b, radius }, Layout::Mantle) => {
                let axis = Vec3::from(*b) - Vec3::from(*a);
                let v = axis.try_normalize().unwrap_or(Vec3::Z);
                (
                    Vec3::from(*a),
                    tangent(v),
                    v,
                    Vec2::new(TAU * radius, axis.length() + PI * radius),
                    0.,
                )
            }
            (
                S::Cylinder {
                    center,
                    half_height,
                    radius,
                },
                Layout::Mantle,
            ) => (
                Vec3::from(*center) - Vec3::Z * *half_height,
                Vec3::X,
                Vec3::Z,
                Vec2::new(TAU * radius, 2. * half_height),
                0.,
            ),
            _ => return Err(bad()),
        };
        if !origin.is_finite()
            || !u.is_finite()
            || !v.is_finite()
            || !size.is_finite()
            || size.min_element() <= 0.
            || !tip.is_finite()
        {
            return Err(bad());
        }
        Ok(Patch {
            origin,
            u,
            v,
            size,
            tip,
        })
    }
}

// Clip in world space before allocating. A kilometre-wide ground triangle
// shouldn't force every six-millimetre wall texel to become a metre wide.
fn clip(tri: [Vec3; 3], d: &DomainConfig) -> Vec<Vec3> {
    let mut poly = tri.to_vec();
    for axis in 0..3 {
        for sign in [-1., 1.] {
            let limit = if sign > 0. {
                d.domain_max[axis]
            } else {
                d.domain_min[axis]
            };
            let Some(mut prev) = poly.last().copied() else {
                return poly;
            };
            let mut next = Vec::with_capacity(poly.len() + 1);
            for p in poly {
                let a = sign * (prev[axis] - limit);
                let b = sign * (p[axis] - limit);
                if a * b < 0. {
                    next.push(prev.lerp(p, a / (a - b)));
                }
                if b <= 0. {
                    next.push(p);
                }
                prev = p;
            }
            poly = next;
        }
    }
    poly
}

// Static mesh charts store just their own three vertices, never a copy of
// the entire input mesh per face. Put the longest edge across the atlas.
fn facets(
    c: &Collider,
    m: &TriangleMeshData,
    d: &DomainConfig,
    out: &mut Vec<Chart>,
) -> FluidResult<()> {
    for indices in &m.triangles {
        let poly = clip(indices.map(|i| Vec3::from(m.vertices[i as usize])), d);
        for i in 2..poly.len() {
            let mut t = [poly[0], poly[i - 1], poly[i]];
            let edge = |k: usize| t[k].distance_squared(t[(k + 1) % 3]);
            let base = (0..3).max_by(|&a, &b| edge(a).total_cmp(&edge(b))).unwrap();
            t.rotate_left(base);
            if (t[1] - t[0]).cross(t[2] - t[0]).length_squared() < 1e-20 {
                continue;
            }
            let owner = Collider {
                id: c.id.clone(),
                shape: ColliderShape::TriangleMesh(TriangleMeshData {
                    vertices: t.map(|p| p.to_array()).to_vec(),
                    triangles: vec![[0, 1, 2]],
                }),

                linear_velocity: c.linear_velocity,
                angular_velocity: c.angular_velocity,
                keyframes: Vec::new(),
                pivot: c.pivot,
                sticky: true,
                enabled: true,
                friction_override: c.friction_override,
                adhesion_override: c.adhesion_override,
            };
            out.push(Chart::new(u32::MAX, Layout::Triangle, owner));
            if out.len() > MAX_CHARTS {
                return Err(too_many());
            }
        }
    }
    Ok(())
}

#[derive(Default, Debug, Clone, Copy)]
pub(super) struct Bounds {
    pub lo: Vec3,
    pub hi: Vec3,
    pub end: u32,
}

// Preorder BVH with a stackless skip pointer: no per-particle loop over
// the whole triangle soup. Built once; playback only needs the UV charts.
fn index_mesh(charts: &mut [Chart], base: usize) {
    if charts.is_empty() {
        return;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for c in charts.iter_mut() {
        let [a, b, d] = triangle(&c.owner).unwrap();
        c.bounds.lo = a.min(b).min(d);
        c.bounds.hi = a.max(b).max(d);
        lo = lo.min(c.bounds.lo);
        hi = hi.max(c.bounds.hi);
    }
    let extent = hi - lo;
    let axis = if extent.x >= extent.y.max(extent.z) {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let middle = charts.len() / 2;
    charts.select_nth_unstable_by(middle, |a, b| {
        let centre = |c: &Chart| c.bounds.lo[axis] + c.bounds.hi[axis];
        centre(a).total_cmp(&centre(b))
    });
    charts.swap(0, middle);
    charts[0].bounds = Bounds {
        lo,
        hi,
        end: (base + charts.len()) as u32,
    };
    let (left, right) = charts[1..].split_at_mut(middle);
    index_mesh(left, base + 1);
    index_mesh(right, base + 1 + middle);
}

pub(super) fn too_many() -> FluidError {
    FluidError::InvalidConfig("wetting atlas exceeds 65535 patches or 4M texels; simplify sticky meshes or select fewer receivers".into())
}

pub(super) fn automatic(
    domain: &DomainConfig,
    colliders: &[Collider],
    other_bytes: u64,
) -> FluidResult<Vec<Chart>> {
    use ColliderShape as S;
    use Face::*;
    let mut charts = Vec::new();
    let mut facets_out = Vec::new();
    let mut primitive = 0;
    for c in colliders.iter().filter(|c| c.enabled) {
        let index = primitive;
        primitive += u32::from(c.shape.is_analytic());
        if !c.sticky {
            continue;
        }
        let mut push = |face| charts.push(Chart::new(index, face, c.clone()));
        match &c.shape {
            S::Box { .. } => {
                for face in [
                    PositiveX, NegativeX, PositiveY, NegativeY, PositiveZ, NegativeZ,
                ] {
                    push(Layout::Box(face));
                }
            }
            S::Plane { normal, offset } => {
                if let Some(face) = plane(c, domain, Vec3::from(*normal), *offset) {
                    push(face);
                }
            }
            S::TriangleMesh(mesh) => facets(c, mesh, domain, &mut facets_out)?,
            S::Cylinder { .. } => {
                push(Layout::Mantle);
                push(Layout::Disk { top: true });
                push(Layout::Disk { top: false });
            }
            S::Capsule { .. } | S::Sphere { .. } => push(Layout::Mantle),
        }
    }
    if charts.len() + facets_out.len() > MAX_CHARTS {
        return Err(too_many());
    }
    index_mesh(&mut facets_out, charts.len());
    charts.extend(facets_out);
    if charts.is_empty() {
        return Ok(charts);
    }
    let sizes = charts
        .iter()
        .map(|c| c.patch().map(|p| p.size))
        .collect::<FluidResult<Vec<_>>>()?;
    // Keep a single pitch across all faces. Include staging, two packed
    // states, hit words, chart descriptors and other resident solvers.
    let fixed = domain
        .estimate_vram_bytes()
        .saturating_add(other_bytes)
        .saturating_add((charts.len() * size_of::<GpuChart>()) as u64);
    let budget = domain.memory_budget.max_vram_bytes;
    let available = ((budget.saturating_sub(fixed) / 52).min(MAX_CELLS as u64)) as usize;
    if available < charts.len() * 64 {
        return Err(FluidError::MemoryBudgetExceeded {
            requested_bytes: fixed.saturating_add((charts.len() * 64 * 52) as u64),
            budget_bytes: budget,
            context: "automatic wetting (8×8 minimum per face)".into(),
        });
    }
    let resolution = |size: Vec2, pitch: f32| {
        (size / pitch)
            .ceil()
            .clamp(Vec2::splat(8.), Vec2::splat(4096.))
            .as_uvec2()
            .to_array()
    };
    let count = |pitch| {
        sizes
            .iter()
            .map(|&size| {
                let [w, h] = resolution(size, pitch);
                u64::from(w) * u64::from(h)
            })
            .sum::<u64>()
    };
    let mut pitch = PITCH;
    if count(pitch) > available as u64 {
        let mut lower = pitch;
        while count(pitch) > available as u64 {
            pitch *= 2.;
        }
        for _ in 0..20 {
            let mid = (lower + pitch) * 0.5;
            if count(mid) > available as u64 {
                lower = mid;
            } else {
                pitch = mid;
            }
        }
    }
    for (chart, size) in charts.iter_mut().zip(sizes) {
        chart.resolution = resolution(size, pitch);
    }
    Ok(charts)
}
