//! Independent gravity-capillary ripple sheet on a moving or pinned film.
//! The wave state is optical displacement, never a second volume source.
//! Only an explicit drop with nonzero volume deposits into the mobile layer.
use crate::{
    FluidError, FluidResult,
    collider::{Collider, ColliderShape},
    gpu_context::GpuContext,
};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    pub center: [f32; 2],
    pub radii: [f32; 2],
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grout {
    pub spacing: [f32; 2],
    #[serde(default)]
    pub offset: [f32; 2],
    pub width_m: f32,
    pub depth_m: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drop {
    /// One-based step including preroll.
    pub frame: u32,
    pub center: [f32; 2],
    pub radius_m: f32,
    pub impulse_m_s: f32,
    #[serde(default)]
    pub volume_ml: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CapillaryConfig {
    /// Optional elliptical fill. Otherwise use the layer's normal initial state.
    pub pool: Option<Pool>,
    pub grout: Option<Grout>,
    /// Additional signed bed heights in metres, one per cell (row major).
    pub bed: Vec<f32>,
    pub drops: Vec<Drop>,
    /// Id of a keyed, upright box in the solver (XY chart).
    pub driver: Option<String>,
    pub sigma_n_m: f32,
    pub density_kg_m3: f32,
    pub depth_m: f32,
    pub damping_s: f32,
    /// Dynamic viscosity for short-wave damping (Pa s).
    pub viscosity: f32,
    pub yield_pa: f32,
    pub wake_gain: f32,
}
impl Default for CapillaryConfig {
    fn default() -> Self {
        Self {
            pool: None,
            grout: None,
            bed: vec![],
            drops: vec![],
            driver: None,
            sigma_n_m: 0.058,
            density_kg_m3: 1060.,
            depth_m: 0.0018,
            damping_s: 3.5,
            viscosity: 0.0045,
            yield_pa: 1.3,
            wake_gain: 4.0,
        }
    }
}
impl CapillaryConfig {
    pub(crate) fn validate(&self, res: [u32; 2]) -> FluidResult<()> {
        let check = |ok: bool, why: &str| {
            if ok {
                Ok(())
            } else {
                Err(FluidError::InvalidConfig(format!("capillary.{why}")))
            }
        };
        check(
            res.into_iter().all(|n| n <= 1024),
            "resolution must be at most 1024 per axis",
        )?;
        check(
            (self.bed.is_empty() || self.bed.len() == (res[0] * res[1]) as usize)
                && self.bed.iter().all(|h| h.abs() <= 1.),
            "bed needs one finite height in -1..1 m per cell",
        )?;
        if let Some(p) = &self.pool {
            check(
                Vec2::from(p.center).is_finite()
                    && p.radii.into_iter().all(|r| (0.0001..=100.).contains(&r)),
                "pool requires finite center and positive radii",
            )?;
        }
        if let Some(g) = &self.grout {
            check(
                g.spacing
                    .into_iter()
                    .all(|s| s.is_finite() && s > g.width_m)
                    && Vec2::from(g.offset).is_finite()
                    && (0.0001..=1.).contains(&g.width_m)
                    && (0.0..=0.25).contains(&g.depth_m),
                "grout requires positive width below spacing and depth 0..0.25 m",
            )?;
        }
        let mut last = 0;
        for drop in &self.drops {
            check(
                drop.frame > last
                    && Vec2::from(drop.center).is_finite()
                    && (0.0001..=10.).contains(&drop.radius_m)
                    && drop.impulse_m_s.abs() <= 5.
                    && (0.0..=10000.).contains(&drop.volume_ml),
                "drops need increasing positive frames and finite, bounded sizes and impulses",
            )?;
            last = drop.frame;
        }
        check(
            (0.0..=2.).contains(&self.sigma_n_m)
                && (1.0..=10000.).contains(&self.density_kg_m3)
                && (0.00001..=0.1).contains(&self.depth_m)
                && (0.0..=1000.).contains(&self.damping_s)
                && (0.0..=1000.).contains(&self.viscosity)
                && (0.0..=10000.).contains(&self.yield_pa)
                && (0.0..=100.).contains(&self.wake_gain),
            "physical parameters are out of range",
        )
    }

    pub(crate) fn bed_z(&self, p: Vec2, i: usize) -> f32 {
        let mut z = self.bed.get(i).copied().unwrap_or(0.);
        if let Some(g) = &self.grout {
            let pitch = Vec2::from(g.spacing);
            let q = (p - Vec2::from(g.offset)) / pitch;
            let dist = ((q - q.round()) * pitch).abs().min_element();
            let t = (2. * dist / g.width_m).clamp(0., 1.);
            z -= g.depth_m * (1. - t * t * (3. - 2. * t));
        }
        z
    }

    pub(crate) fn fill(&self, p: Vec2, head: f32, bed: f32) -> f32 {
        let wet = if let Some(pool) = &self.pool {
            let d = ((p - Vec2::from(pool.center)) / Vec2::from(pool.radii)).length();
            let a = ((1. - d) / 0.09).clamp(0., 1.);
            a * a * (3. - 2. * a)
        } else {
            1.0
        };
        wet * (head - bed).max(0.)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Uniforms {
    dims: [u32; 4],
    grid: [f32; 4],
    physics: [f32; 4],
    time: [f32; 4],
    body: [f32; 4],
    tool: [f32; 4],
    motion: [f32; 4],
    impact: [f32; 4],
    kick: [f32; 4],
}

// Each dispatch sees its own immutable pose within a single submission.
// WebGPU allows at most 256-byte uniform alignment; both solvers cap at 256 steps.
const POSE_STRIDE: u32 = 256;

struct Waves {
    chart: Grid,
    uniform: wgpu::Buffer,
    states: [wgpu::Buffer; 2],
    groups: Vec<wgpu::BindGroup>,
    drive: wgpu::ComputePipeline,
    lap: wgpu::ComputePipeline,
    advance: wgpu::ComputePipeline,
    phase: usize,
    params: Uniforms,
    frame: u32,
    bulk_steps: u32,
}

pub(crate) struct Sheet {
    pub bed: wgpu::Buffer,
    pub force: wgpu::Buffer,
    waves: Option<Waves>,
}

pub(crate) fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}
pub(crate) fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: b.as_entire_binding(),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub dims: [u32; 2],
    pub origin: [f32; 2],
    pub pitch: (f32, f32),
    pub film: bool,
    pub plane_origin: [f32; 3],
    pub gravity: f32,
    pub u: [f32; 3],
    pub v: [f32; 3],
}

impl Grid {
    pub fn position(self, i: usize) -> Vec2 {
        let nx = self.dims[0] as usize;
        Vec2::from(self.origin)
            + Vec2::new((i % nx) as f32 + 0.5, (i / nx) as f32 + 0.5) * Vec2::from(self.pitch)
    }
}

impl Sheet {
    pub fn new(
        ctx: &GpuContext,
        cfg: Option<&CapillaryConfig>,
        grid: Grid,
        bulk: [&wgpu::Buffer; 2],
    ) -> FluidResult<Self> {
        let device = &ctx.device;
        let [x, y] = grid.dims;
        let count = if cfg.is_some() { u64::from(x * y) } else { 1 };
        let make = |label, bytes| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let bed = make("film bed", 4 * count);
        let force = make("film forcing", 16 * count);
        let Some(cfg) = cfg else {
            return Ok(Self {
                bed,
                force,
                waves: None,
            });
        };
        let heights: Vec<f32> = (0..count as usize)
            .map(|i| cfg.bed_z(grid.position(i), i))
            .collect();
        ctx.queue.write_buffer(&bed, 0, cast_slice(&heights));
        let states = [
            make("capillary A", 16 * count),
            make("capillary B", 16 * count),
        ];
        let laplacian = make("capillary Laplacian", 4 * count);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capillary parameters"),
            size: u64::from(POSE_STRIDE) * 256,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capillary sheet"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage(1, false),
                storage(2, false),
                storage(3, false),
                storage(4, false),
                storage(5, true),
                storage(6, false),
            ],
        });
        let mut groups = vec![];
        for field in bulk {
            for phase in 0..2 {
                groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("capillary time levels"),
                    layout: &layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &uniform,
                                offset: 0,
                                size: wgpu::BufferSize::new(size_of::<Uniforms>() as u64),
                            }),
                        },
                        entry(1, field),
                        entry(2, &states[phase]),
                        entry(3, &states[1 - phase]),
                        entry(4, &laplacian),
                        entry(5, &bed),
                        entry(6, &force),
                    ],
                }));
            }
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = ctx.create_shader("capillary", crate::shaders::CAPILLARY);
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("capillary"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let [ox, oy] = grid.origin;
        let (dx, dy) = grid.pitch;
        let params = Uniforms {
            dims: [x, y, u32::from(grid.film), 0],
            grid: [ox, oy, dx, dy],
            physics: [
                grid.gravity,
                cfg.sigma_n_m / cfg.density_kg_m3,
                cfg.depth_m,
                cfg.damping_s,
            ],
            time: [0., 0., 0., cfg.wake_gain],
            ..Default::default()
        };
        let waves = Waves {
            chart: grid,
            uniform,
            states,
            groups,
            drive: pipeline("drive_sheet"),
            lap: pipeline("sheet_laplacian"),
            advance: pipeline("step_sheet"),
            phase: 0,
            frame: 0,
            bulk_steps: 1,
            params,
        };
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(FluidError::GpuExecution(format!(
                "capillary shader validation failed: {e}"
            )));
        }
        Ok(Self {
            bed,
            force,
            waves: Some(waves),
        })
    }

    pub fn prepare(
        &mut self,
        ctx: &GpuContext,
        cfg: Option<&CapillaryConfig>,
        dt: f32,
        substeps: u32,
        colliders: &[Collider],
    ) -> FluidResult<()> {
        let (Some(w), Some(cfg)) = (&mut self.waves, cfg) else {
            return Ok(());
        };
        let p = &mut w.params;
        let [ox, oy, dx, dy] = p.grid;
        // Highest eigenvalue of -Lap and the dispersive fourth-order
        // term determine the stability interval, independently of bulk CFL.
        let k = 4. * (dx.recip().powi(2) + dy.recip().powi(2));
        let omega = (p.physics[2] * k * (p.physics[0] + p.physics[1] * k)).sqrt();
        let steps = (dt * omega / 1.5).ceil().max(1.) as u32;
        if !dt.is_finite() || dt <= 0. || steps > 256 {
            return Err(FluidError::InvalidConfig(
                "capillary CFL: use a higher fps or larger spacing".into(),
            ));
        }
        // A moving contact drives both layers on the bulk clock. Drop-only
        // sheets keep their independent CFL cadence and single injection.
        w.bulk_steps = substeps;
        let drives = if cfg.driver.is_some() { substeps } else { 1 };
        p.dims[3] = steps.div_ceil(drives);
        p.time[1] = dt / drives as f32;
        p.time[0] = p.time[1] / p.dims[3] as f32;
        p.impact = [0.; 4];
        p.kick = [0., 2. * cfg.viscosity / cfg.density_kg_m3, 0., 0.];
        let frame = w.frame + 1;
        if let Ok(i) = cfg.drops.binary_search_by_key(&frame, |d| d.frame) {
            let drop = &cfg.drops[i];
            let [x, y] = drop.center;
            let r = drop.radius_m.max(dx.max(dy));
            // Normalize the sampled Gaussian, including clipped edge
            // impacts. A kick without an explicit volume adds no liquid.
            let range = |origin: f32, step: f32, c: f32, n: u32| {
                (((c - 3. * r - origin) / step).floor() as u32)
                    ..(((c + 3. * r - origin) / step).ceil() as u32).min(n)
            };
            let mut sum = 0.0f64;
            for j in range(oy, dy, y, p.dims[1]) {
                for i in range(ox, dx, x, p.dims[0]) {
                    let d = Vec2::new(
                        ox + (i as f32 + 0.5) * dx - x,
                        oy + (j as f32 + 0.5) * dy - y,
                    ) / r;
                    if d.length_squared() < 9. {
                        sum += f64::from((-d.length_squared()).exp());
                    }
                }
            }
            if sum == 0. {
                return Err(FluidError::InvalidConfig(format!(
                    "capillary drop outside grid at step {frame}"
                )));
            }
            p.impact = [x, y, r, drop.volume_ml * 1e-6 / (sum as f32 * dx * dy)];
            p.kick[0] = drop.impulse_m_s;
        }
        if let Some(id) = &cfg.driver {
            let mut matches = colliders.iter().filter(|c| c.enabled && c.id == *id);
            let Some(c) = matches.next() else {
                return Err(FluidError::InvalidConfig(format!(
                    "capillary.driver: missing collider '{id}'"
                )));
            };
            let ColliderShape::Box {
                center,
                half_extents,
            } = c.shape
            else {
                return Err(FluidError::InvalidConfig(
                    "capillary.driver must be a Box".into(),
                ));
            };
            let pose = c.pose(frame.into(), dt);
            let u0 = Vec3::from(w.chart.u).normalize();
            let v0 = Vec3::from(w.chart.v).normalize();
            let local = glam::Mat3::from_cols(u0, v0, u0.cross(v0)).transpose();
            if matches.next().is_some() || (local * (pose.rotation * Vec3::Z)).z < 0.99999 {
                return Err(FluidError::InvalidConfig(
                    "capillary.driver must identify one upright box".into(),
                ));
            }
            let world = pose.world(center.into());
            let centre = local * (world - Vec3::from(w.chart.plane_origin));
            let u = local * (pose.rotation * Vec3::X);
            let velocity = local * pose.velocity(world);
            p.body = [centre.x, centre.y, u.x, u.y];
            p.tool = [
                half_extents[0],
                half_extents[1],
                centre.z - half_extents[2],
                (local * pose.angular_velocity).z,
            ];
            p.motion = [velocity.x, velocity.y, 1., velocity.z];
        }
        w.frame = frame;
        let mut records = vec![[0u8; POSE_STRIDE as usize]; drives as usize];
        for (i, record) in records.iter_mut().enumerate() {
            // Keyframe interpolation is linear with constant angular velocity
            // between consecutive integer frames. Time runs back from the end.
            p.time[2] = (drives - 1 - i as u32) as f32 * p.time[1];
            record[..size_of::<Uniforms>()].copy_from_slice(bytes_of(p));
            p.impact = [0.; 4];
        }
        ctx.queue.write_buffer(&w.uniform, 0, cast_slice(&records));
        Ok(())
    }

    pub fn drive(&self, pass: &mut wgpu::ComputePass<'_>, a: bool, wg: u32, step: u32) {
        if let Some(w) = &self.waves {
            if step != 0 && w.params.motion[2] == 0. {
                return;
            }
            pass.set_pipeline(&w.drive);
            pass.set_bind_group(
                0,
                &w.groups[usize::from(!a) * 2 + w.phase],
                &[step * POSE_STRIDE],
            );
            dispatch_sheet(pass, wg);
        }
    }
    pub fn advance(&mut self, pass: &mut wgpu::ComputePass<'_>, a: bool, wg: u32, step: u32) {
        if let Some(w) = &mut self.waves {
            let step = if w.params.motion[2] == 0. {
                if step + 1 != w.bulk_steps {
                    return;
                }
                0
            } else {
                step
            };
            for _ in 0..w.params.dims[3] {
                pass.set_pipeline(&w.lap);
                pass.set_bind_group(
                    0,
                    &w.groups[usize::from(!a) * 2 + w.phase],
                    &[step * POSE_STRIDE],
                );
                dispatch_sheet(pass, wg);
                pass.set_pipeline(&w.advance);
                dispatch_sheet(pass, wg);
                w.phase = 1 - w.phase;
            }
        }
    }
    pub fn read(&self, ctx: &GpuContext) -> FluidResult<Vec<[f32; 4]>> {
        if let Some(w) = &self.waves {
            ctx.read_buffer_typed(
                &w.states[w.phase],
                (w.params.dims[0] * w.params.dims[1]) as usize,
            )
        } else {
            Ok(vec![])
        }
    }
}

/// Contour only the bulk depth; perturbing this test with a ringing
/// height field makes the shore flicker. Filter *surface elevation*
/// rather than depth so submerged tile joints do not emboss the pool.
pub(crate) fn surface(
    patch: &crate::thin_film::ThinFilmConfig,
    fields: &[[f32; 4]],
    cutoff: f32,
    scale: f32,
    base: Option<f32>,
) -> crate::sequence::Surface {
    let started = std::time::Instant::now();
    let [nx, ny] = patch.resolution.map(|n| n as usize);
    let (bulk, ripples) = fields.split_at(nx * ny);
    let mobile: Vec<_> = bulk
        .iter()
        .enumerate()
        .map(|(i, &[h, q, r, mask])| {
            if base.is_none() {
                return [h, q, r, mask];
            }
            let left = if i.is_multiple_of(nx) {
                0.
            } else {
                bulk[i - 1][1]
            };
            let bottom = if i < nx { 0. } else { bulk[i - nx][2] };
            [
                h,
                0.5 * (q + left),
                0.5 * (r + bottom),
                (h * 3500.).clamp(0., 1.),
            ]
        })
        .collect();
    let film = crate::thin_film::ThinFilmConfig {
        capillary: None,
        ..patch.clone()
    };
    let mut s = film.surface(&mobile, cutoff, scale);
    let pitch = Vec2::from(patch.cell_size());
    let origin = Vec3::from(patch.origin);
    let u = Vec3::from(patch.tangent_u).normalize();
    let v = Vec3::from(patch.tangent_v).normalize();
    let n = u.cross(v).normalize();
    let index = |x: i32, y: i32| {
        x.clamp(0, nx as i32 - 1) as usize + nx * y.clamp(0, ny as i32 - 1) as usize
    };
    let mut heights = Vec::with_capacity(nx * ny);
    for (i, cell) in mobile.iter().enumerate() {
        let x = (i % nx) as i32;
        let y = (i / nx) as i32;
        let eta = |i: usize| mobile[i][0] * scale + ripples[i][3];
        let mut sum = 4. * eta(i);
        let mut weight = 4.;
        for j in [
            index(x - 1, y),
            index(x + 1, y),
            index(x, y - 1),
            index(x, y + 1),
        ] {
            if mobile[j][0] > cutoff {
                sum += eta(j);
                weight += 1.;
            }
        }
        heights.push(if cell[0] > cutoff {
            sum / weight + ripples[i][0]
        } else {
            ripples[i][3]
        });
    }
    let mut wave = Vec::with_capacity(s.mesh.vertex_count());
    let mut foam = Vec::with_capacity(s.mesh.vertex_count());
    let mut z = Vec::with_capacity(s.mesh.vertex_count());
    let mut bed = Vec::with_capacity(s.mesh.vertex_count());
    for (k, pair) in s
        .mesh
        .positions
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .enumerate()
    {
        let point = Vec3::from(pair[1]);
        let r = point - origin;
        let grid = Vec2::new(r.dot(u), r.dot(v)) / pitch - 0.5;
        let [x, y] = grid.floor().as_ivec2().to_array();
        let t = grid - grid.floor();
        let read = |a: i32, b: i32| {
            let i = index(a, b);
            let grad = Vec2::new(
                heights[index(a + 1, b)] - heights[index(a - 1, b)],
                heights[index(a, b + 1)] - heights[index(a, b - 1)],
            ) / (2. * pitch);
            glam::Vec4::new(heights[i], grad.x, grad.y, ripples[i][3])
        };
        let q = read(x, y)
            .lerp(read(x + 1, y), t.x)
            .lerp(read(x, y + 1).lerp(read(x + 1, y + 1), t.x), t.y);
        let raw = |a, b| glam::Vec4::from(ripples[index(a, b)]);
        let a = raw(x, y)
            .lerp(raw(x + 1, y), t.x)
            .lerp(raw(x, y + 1).lerp(raw(x + 1, y + 1), t.x), t.y);
        let h = s.scalars[0].1[2 * k];
        let coverage = (h / cutoff.max(0.00008)).clamp(0., 1.);
        let tail = (Vec3::from(pair[0]) - point).dot(n).max(1e-6);
        let height = tail + coverage * ((q.x - q.w).max(1e-6) - tail);
        let foot = point + n * (q.w + 0.000035);
        *pair = [(foot + height * n).to_array(), foot.to_array()];
        s.mesh.normals[k * 2] = (n - u * q.y - v * q.z).normalize().to_array();
        s.mesh.velocities[k * 2] = (Vec3::from(s.mesh.velocities[k * 2]) + n * a.y).to_array();
        wave.extend([a.x, 0.]);
        foam.extend([a.z, 0.]);
        bed.extend([q.w; 2]);
        z.extend([q.w + height - base.unwrap_or(0.), q.w - base.unwrap_or(0.)]);
    }
    if base.is_some() {
        s.scalars.insert(0, ("height", z));
        s.scalars.insert(1, ("foam", foam));
    } else {
        s.scalars.push(("foam", foam));
    }
    s.scalars.push(("capillary", wave));
    s.scalars.push(("bed", bed));
    s.mesh.extract_ms = started.elapsed().as_secs_f64() * 1000.;
    s
}

// 4096² cells at 128 lanes require 131072 groups. All sheet entry
// points flatten the two-dimensional launch and guard their tail.
pub(crate) fn dispatch_sheet(pass: &mut wgpu::ComputePass<'_>, groups: u32) {
    let rows = groups.div_ceil(65535).max(1);
    pass.dispatch_workgroups(groups.div_ceil(rows), rows, 1);
}
