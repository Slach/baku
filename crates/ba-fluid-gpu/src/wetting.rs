//! One-way receiver-local wetting. Unlike the optional, mass-transferring
//! `thin_film` solver this is a contact-history shading layer. No primary
//! particle is removed or counted again as additional fluid mass.
use crate::{
    DomainConfig, FluidError, FluidResult, collider::Collider, sequence::Surface,
    thin_film::ThinFilmConfig,
};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Face {
    #[serde(rename = "+x")]
    PositiveX,
    #[serde(rename = "-x")]
    NegativeX,
    #[serde(rename = "+y")]
    PositiveY,
    #[serde(rename = "-y")]
    NegativeY,
    #[serde(rename = "+z")]
    PositiveZ,
    #[serde(rename = "-z")]
    NegativeZ,
}

impl Face {
    fn basis(self) -> (Vec3, Vec3) {
        match self {
            Self::PositiveX => (Vec3::Y, Vec3::Z),
            Self::NegativeX => (-Vec3::Y, Vec3::Z),
            Self::PositiveY => (-Vec3::X, Vec3::Z),
            Self::NegativeY => (Vec3::X, Vec3::Z),
            Self::PositiveZ => (Vec3::X, Vec3::Y),
            Self::NegativeZ => (-Vec3::X, Vec3::Y),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receiver {
    pub collider: String,
    pub face: Face,
    #[serde(default = "default_resolution")]
    pub resolution: [u32; 2],
}

fn default_resolution() -> [u32; 2] {
    [128, 128]
}

/// Bind pose and trajectory accompany the cache for arbitrary-order seeks.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Chart {
    primitive: u32,
    face: Face,
    owner: Collider,
    pub(crate) resolution: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuChart {
    span: [u32; 4],
    origin: [f32; 4],
    u: [f32; 4],
    v: [f32; 4],
    flow: [f32; 4],
}

impl Chart {
    fn patch(&self) -> FluidResult<ThinFilmConfig> {
        let crate::collider::ColliderShape::Box {
            center,
            half_extents,
        } = self.owner.shape
        else {
            return Err(FluidError::InvalidConfig(
                "wetting receivers require a box face".into(),
            ));
        };
        let (u, v) = self.face.basis();
        let n = u.cross(v);
        let h = Vec3::from(half_extents);
        let origin = Vec3::from(center) + (n - u - v) * h;
        let cfg = ThinFilmConfig {
            origin: origin.to_array(),
            tangent_u: u.to_array(),
            tangent_v: v.to_array(),
            width_m: 2.0 * u.abs().dot(h),
            height_m: 2.0 * v.abs().dot(h),
            resolution: self.resolution,
            ..Default::default()
        };
        cfg.validate()?;
        Ok(cfg)
    }

    fn cells(&self) -> usize {
        self.resolution[0] as usize * self.resolution[1] as usize
    }
}

pub(crate) fn bind(receivers: &[Receiver], colliders: &[Collider]) -> FluidResult<Vec<Chart>> {
    let mut charts = Vec::new();
    for entry in receivers {
        let mut available = colliders
            .iter()
            .filter(|c| c.enabled && c.shape.is_analytic())
            .enumerate()
            .filter(|(_, c)| c.id == entry.collider);
        let Some((index, c)) = available.next() else {
            return Err(FluidError::InvalidConfig(format!(
                "missing wetting collider '{}'; name an enabled Box",
                entry.collider
            )));
        };
        if available.next().is_some()
            || charts
                .iter()
                .any(|other: &Chart| other.owner.id == entry.collider && other.face == entry.face)
        {
            return Err(FluidError::InvalidConfig(format!(
                "ambiguous or repeated wetting face on '{}'",
                entry.collider
            )));
        }
        charts.push(Chart {
            primitive: index as u32,
            owner: c.clone(),
            face: entry.face,
            resolution: entry.resolution,
        });
    }
    validate(&charts)?;
    Ok(charts)
}

pub(crate) fn validate(charts: &[Chart]) -> FluidResult<usize> {
    let mut total = 0;
    for chart in charts {
        chart.owner.validate()?;
        chart.patch()?;
        total += chart.cells();
        if charts.len() > 64 || total > 4_194_304 {
            return Err(FluidError::InvalidConfig(
                "wetting atlas exceeds 64 faces or 4M texels; reduce receiver resolution".into(),
            ));
        }
    }
    Ok(total)
}

pub(crate) fn descriptors(
    charts: &[Chart],
    domain: &DomainConfig,
    frame: u32,
) -> FluidResult<Vec<GpuChart>> {
    let mut offset = 0;
    charts
        .iter()
        .map(|chart| {
            let patch = chart.patch()?;
            let (u, v) = chart.face.basis();
            let dt = domain.frame_dt();
            let pose = chart.owner.pose(frame.into(), dt);
            let gravity = pose.rotation.conjugate() * Vec3::from(domain.gravity);
            let (du, dv) = patch.cell_size();
            let [w, h] = chart.resolution;
            let gpu = GpuChart {
                span: [chart.primitive, offset, w, h],
                origin: Vec3::from(patch.origin).extend(0.0).to_array(),
                u: u.extend(du.recip()).to_array(),
                v: v.extend(dv.recip()).to_array(),
                flow: [gravity.dot(u), gravity.dot(v), dt, domain.voxel_size()],
            };
            offset += w * h;
            Ok(gpu)
        })
        .collect()
}

/// Recover sub-texel contact outlines from the neighbouring wet samples.
/// Every vertex is a front/back pair. Moving both tangentially together
/// keeps the film closed and attached. A lone wet sample becomes a round
/// bead instead of a two-by-two rectangle; state and attributes are exact.
fn refine_contact_line(surface: &mut Surface, patch: &ThinFilmConfig, cells: &[[f32; 4]]) {
    let [width, height] = patch.resolution;
    let (du, dv) = patch.cell_size();
    let u = Vec3::from(patch.tangent_u);
    let v = Vec3::from(patch.tangent_v);
    let origin = Vec3::from(patch.origin);
    for (i, pair) in surface
        .mesh
        .positions
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .enumerate()
    {
        if surface.scalars[1].1[2 * i] > 0.02 || surface.scalars[0].1[2 * i] > 1e-6 {
            continue;
        }
        let point = Vec3::from(pair[1]) - origin;
        let x = (point.dot(u) / du).floor() as i32;
        let y = (point.dot(v) / dv).floor() as i32;
        let mut centre = glam::Vec2::ZERO;
        let mut weight = 0.0;
        for j in (y - 1).max(0)..=(y + 1).min(height as i32 - 1) {
            for k in (x - 1).max(0)..=(x + 1).min(width as i32 - 1) {
                let c = cells[(j as u32 * width + k as u32) as usize];
                let w = c[3].max((c[0] * 1000.0).min(1.0));
                centre += w * glam::Vec2::new((k - x) as f32, (j - y) as f32);
                weight += w;
            }
        }
        if weight > 0.0 {
            let dir = centre / weight;
            // Stay in the same cell neighbourhood even at diagonal contact.
            let shift = (dir - dir.clamp_length_max(0.64)).clamp_length_max(0.72);
            let delta = u * (du * shift.x) + v * (dv * shift.y);
            for p in pair {
                *p = (Vec3::from(*p) + delta).to_array();
            }
        }
    }
}

pub(crate) fn surface(
    charts: &[Chart],
    cells: &[[f32; 4]],
    frame: u32,
    dt: f32,
) -> FluidResult<Surface> {
    if cells.len() != validate(charts)? || !crate::export::all_finite(cells.as_flattened()) {
        return Err(FluidError::InvalidGeometry("invalid wetting atlas".into()));
    }
    let mut out = Surface {
        mesh: Default::default(),
        scalars: vec![
            ("thickness", vec![]),
            ("wet_mask", vec![]),
            ("receiver", vec![]),
        ],
    };
    let mut offset = 0;
    for (id, chart) in charts.iter().enumerate() {
        let pose = chart.owner.pose(frame.into(), dt);
        let mut patch = chart.patch()?;
        // A tiny separation avoids a coincident refractive back interface.
        patch.origin = pose
            .world(Vec3::from(patch.origin) + Vec3::from(patch.normal()) * 0.00004)
            .to_array();
        patch.tangent_u = (pose.rotation * Vec3::from(patch.tangent_u)).to_array();
        patch.tangent_v = (pose.rotation * Vec3::from(patch.tangent_v)).to_array();
        let end = offset + chart.cells();
        let mut layer = patch.surface(&cells[offset..end], 1e-6, 1.0);
        refine_contact_line(&mut layer, &patch, &cells[offset..end]);
        let base = out.mesh.vertex_count() as u32;
        for (&p, &v) in layer.mesh.positions.iter().zip(&layer.mesh.velocities) {
            out.mesh
                .velocities
                .push((pose.velocity(p.into()) + Vec3::from(v)).to_array());
        }
        out.mesh.positions.extend(layer.mesh.positions);
        out.mesh.normals.extend(layer.mesh.normals);
        out.mesh
            .indices
            .extend(layer.mesh.indices.into_iter().map(|i| i + base));
        out.mesh.active_cells += layer.mesh.active_cells;
        for ((_, target), (_, column)) in out.scalars.iter_mut().zip(layer.scalars) {
            target.extend(column);
        }
        out.scalars[2].1.resize(out.mesh.vertex_count(), id as f32);
        offset = end;
    }
    Ok(out)
}
