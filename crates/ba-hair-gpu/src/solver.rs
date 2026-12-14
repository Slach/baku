use crate::{Error, Guide, MAX_COLLIDERS, MAX_GUIDES, POINTS, Pose, Settings, WGSL};
use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};
use std::{sync::mpsc, time::Duration};
use wgpu::BufferUsages as Usage;
use wgpu::util::DeviceExt;
type V = [f32; 4];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Rest {
    pos_len: V,
    intrinsic: V,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Particle {
    point: V,
    velocity: V,
    rotation: V,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Step {
    old_q: V,
    new_q: V,
    old_t: V,
    new_t: V,
    wind_dt: V,
    material: V,
    contact: V,
    info: [u32; 4],
    previous: [V; MAX_COLLIDERS],
    current: [V; MAX_COLLIDERS],
}

const HASH_BYTES: u64 = 32 * 32 * 32 * 32;
/// A synchronised output. The fourth word of each point is signed residual roll, radians.
pub struct Frame {
    pub vertices: Vec<[f32; 4]>,
    /// `None` if the caller did not enable the optional timestamp query feature.
    pub gpu_ms: Option<f64>,
}

impl Frame {
    /// Offsets for a Blender cache carrier with one vertex per guide knot.
    /// The caller owns the dense guide map. Anchors are pinned explicitly:
    /// even round-trip matrix error must not move a skin or tie root.
    pub fn local_offsets(
        &self,
        guides: &[Guide],
        pose: &Pose,
        scale: f32,
    ) -> Result<Vec<[f32; 3]>, Error> {
        if !scale.is_finite()
            || scale <= 0.
            || self.vertices.len() != guides.len().saturating_mul(POINTS)
        {
            return Err(Error::Invalid("incompatible frame, guide count or scale"));
        }
        pose.validate()?;
        let rotation = Quat::from_array(pose.rotation).normalize().conjugate();
        let offset = Vec3::from_array(pose.origin);
        let mut out = Vec::with_capacity(self.vertices.len());
        for (curve, g) in self.vertices.as_chunks::<POINTS>().0.iter().zip(guides) {
            out.push([0.; 3]);
            for (v, p) in curve[1..].iter().zip(&g.points[1..]) {
                let world = Vec3::new(v[0], v[1], v[2]);
                let local = (rotation * (world - offset) - Vec3::from_array(*p)) / scale;
                if !local.is_finite() {
                    return Err(Error::Invalid("invalid guide offset"));
                }
                out.push(local.to_array());
            }
        }
        Ok(out)
    }
}

/// All state belongs to a single take. Input generation and adapter selection
/// live outside the solver; no GPU state is global or acquired on import.
pub struct Solver {
    device: wgpu::Device,
    queue: wgpu::Queue,
    step: wgpu::Buffer,
    grid: wgpu::Buffer,
    output: wgpu::Buffer,
    readback: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    bin: wgpu::ComputePipeline,
    solve: wgpu::ComputePipeline,
    timing: Option<(wgpu::QuerySet, wgpu::Buffer)>,
    options: Settings,
    last: Pose,
    guides: u32,
}

fn pack3(v: [f32; 3], w: f32) -> V {
    [v[0], v[1], v[2], w]
}

impl Solver {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        guides: &[Guide],
        pose: &Pose,
        options: Settings,
    ) -> Result<Self, Error> {
        options.validate()?;
        pose.validate()?;
        if guides.is_empty() || guides.len() > MAX_GUIDES {
            return Err(Error::Invalid("guide count out of range"));
        }
        let limits = device.limits();
        let required = (guides.len() * POINTS * size_of::<Particle>()) as u64;
        if limits.max_storage_buffers_per_shader_stage < 4
            || limits.max_compute_invocations_per_workgroup < 128
            || limits.max_compute_workgroup_size_x < 128
            || limits.max_compute_workgroup_storage_size < 4096
            || limits.max_compute_workgroups_per_dimension < guides.len() as u32
            || required.max(HASH_BYTES) > limits.max_storage_buffer_binding_size
            || required.max(HASH_BYTES) > limits.max_buffer_size
        {
            return Err(Error::Invalid("device limits cannot hold this groom"));
        }
        let mut rest = Vec::with_capacity(guides.len() * POINTS);
        let mut state = Vec::with_capacity(rest.capacity());
        for g in guides {
            let relative = g.intrinsic()?;
            let mut q = Quat::from_array(pose.rotation).normalize();
            for (i, &p) in g.points.iter().enumerate() {
                let d = if i == 0 {
                    Quat::IDENTITY
                } else {
                    Quat::from_array(relative[i - 1])
                };
                let length = if i == 0 {
                    0.
                } else {
                    Vec3::from(p).distance(Vec3::from(g.points[i - 1]))
                };
                q = (q * d).normalize();
                rest.push(Rest {
                    pos_len: pack3(p, length),
                    intrinsic: d.to_array(),
                });
                state.push(Particle {
                    point: pack3(pose.world_point(p), 0.),
                    velocity: [0.; 4],
                    rotation: q.to_array(),
                });
            }
        }
        let empty = |s: &'static str, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(s),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = |label: &'static str, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: Usage::STORAGE,
            })
        };
        let step = empty(
            "hair frame",
            size_of::<Step>() as u64,
            Usage::UNIFORM | Usage::COPY_DST,
        );
        let input = storage("rest rods", bytemuck::cast_slice(&rest));
        let particles = storage("directors", bytemuck::cast_slice(&state));
        let grid = empty("cell moments", HASH_BYTES, Usage::STORAGE | Usage::COPY_DST);
        let n = (state.len() * size_of::<V>()) as u64;
        let output = empty("sampled curves", n, Usage::STORAGE | Usage::COPY_SRC);
        let readback = empty("hair staging", n + 16, Usage::MAP_READ | Usage::COPY_DST);
        let timing = device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
            .then(|| {
                let q = device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("rod solve time"),
                    ty: wgpu::QueryType::Timestamp,
                    count: 2,
                });
                (
                    q,
                    empty("hair queries", 16, Usage::QUERY_RESOLVE | Usage::COPY_SRC),
                )
            });
        let layout_entries: [_; 5] = std::array::from_fn(|i| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: if i == 0 {
                    wgpu::BufferBindingType::Uniform
                } else {
                    wgpu::BufferBindingType::Storage { read_only: i == 1 }
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hair bindings"),
            entries: &layout_entries,
        });
        let buffers = [&step, &input, &particles, &grid, &output];
        let entries: [_; 5] = std::array::from_fn(|i| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: buffers[i].as_entire_binding(),
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hair buffers"),
            layout: &bgl,
            entries: &entries,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hair layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rods.wgsl"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let pipeline = |name: &'static str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            step,
            bindings,
            grid,
            output,
            readback,
            bin: pipeline("scatter"),
            solve: pipeline("rods"),
            timing,
            options,
            last: pose.clone(),
            guides: guides.len() as u32,
        })
    }

    /// Advance by one frame. The returned data is available to the CPU: timings
    /// around this call include upload, dispatch, synchronization and readback.
    pub fn advance(&mut self, pose: &Pose) -> Result<Frame, Error> {
        pose.validate()?;
        let prev = &self.last;
        if pose.spheres.len() != prev.spheres.len()
            || pose
                .spheres
                .iter()
                .zip(&prev.spheres)
                .any(|(a, b)| a[3] != b[3])
        {
            return Err(Error::Invalid(
                "collider identities and radii must stay constant",
            ));
        }
        let o = self.options;
        let mut next = Quat::from_array(pose.rotation).normalize();
        let old = Quat::from_array(prev.rotation).normalize();
        if old.dot(next) < 0. {
            next = -next;
        }
        let mut h = Step {
            old_q: old.to_array(),
            new_q: next.to_array(),
            old_t: pack3(prev.origin, 0.),
            new_t: pack3(pose.origin, 0.),
            wind_dt: pack3(pose.wind, 1. / (o.fps * o.substeps as f32)),
            material: [o.bend, o.twist, o.drag, o.friction],
            contact: [o.margin, o.cohesion, 0., 0.],
            info: [self.guides, o.substeps, pose.spheres.len() as u32, 0],
            ..Step::zeroed()
        };
        h.previous[..prev.spheres.len()].copy_from_slice(&prev.spheres);
        h.current[..pose.spheres.len()].copy_from_slice(&pose.spheres);
        self.queue
            .write_buffer(&self.step, 0, bytemuck::bytes_of(&h));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("bake hair"),
            });
        let coupled = o.friction > 0. || o.cohesion > 0.;
        if coupled {
            encoder.clear_buffer(&self.grid, 0, None);
        }
        {
            let times = self
                .timing
                .as_ref()
                .map(|(q, _)| wgpu::ComputePassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("guide dynamics"),
                timestamp_writes: times,
            });
            pass.set_bind_group(0, &self.bindings, &[]);
            if coupled {
                pass.set_pipeline(&self.bin);
                pass.dispatch_workgroups((self.guides * POINTS as u32).div_ceil(128), 1, 1);
            }
            pass.set_pipeline(&self.solve);
            pass.dispatch_workgroups(self.guides, 1, 1);
        }
        let bytes = self.output.size();
        encoder.copy_buffer_to_buffer(&self.output, 0, &self.readback, 0, bytes);
        if let Some((ref q, ref b)) = self.timing {
            encoder.resolve_query_set(q, 0..2, b, 0);
            encoder.copy_buffer_to_buffer(b, 0, &self.readback, bytes, 16);
        }
        let submitted = self.queue.submit([encoder.finish()]);
        self.last = pose.clone();
        let (tx, rx) = mpsc::channel();
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: Some(Duration::from_secs(30)),
            })
            .map_err(|e| Error::Gpu(format!("poll: {e}")))?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| Error::Gpu(e.to_string()))?
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let buf = slice
            .get_mapped_range()
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let n = bytes as usize;
        let vertices: Vec<V> = bytemuck::cast_slice(&buf[..n]).to_vec();
        let gpu_ms = self.timing.as_ref().map(|_| {
            let ticks: &[u64] = bytemuck::cast_slice(&buf[n..]);
            ticks[1].wrapping_sub(ticks[0]) as f64 * f64::from(self.queue.get_timestamp_period())
                / 1e6
        });
        drop(buf);
        self.readback.unmap();
        if !vertices.iter().flatten().all(|x| x.is_finite()) {
            return Err(Error::Gpu("non-finite guide state".into()));
        }
        Ok(Frame { vertices, gpu_ms })
    }
}
