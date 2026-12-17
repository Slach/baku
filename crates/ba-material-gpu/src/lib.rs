//! Periodic PBR textures synthesized in one GPU compute pass.
use anyhow::{Context, Result, ensure};
use std::{
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use wgpu::{Buffer, BufferUsages as Usage, util::DeviceExt};

/// Indices match the shader's material selector.
pub const PRESETS: &[&str] = &[
    "concrete",
    "brick",
    "asphalt",
    "plaster",
    "metal_brushed",
    "metal_painted",
    "metal_rusted",
    "wood",
    "fabric",
    "stone",
    "ceramic",
    "wet_asphalt",
];

/// Five 8-bit PNGs. Only albedo is tagged sRGB. The normal is tangent-space
/// OpenGL (+Y); roughness, height and metallic are single-channel data.
pub struct Maps {
    pub albedo: Vec<u8>,
    pub roughness: Vec<u8>,
    pub normal: Vec<u8>,
    pub height: Vec<u8>,
    pub metallic: Vec<u8>,
}

/// Generate square tileable maps, including duplicate seam endpoints.
/// The 4096 limit bounds GPU and encoder memory.
pub fn generate(preset: &str, size: u32, seed: u32) -> Result<Maps> {
    Ok(generate_timed(preset, size, seed)?.0)
}

pub struct Timings {
    pub adapter: String,
    /// Hardware timestamps, excluding transfers. None when unsupported.
    pub kernel_ms: Option<f64>,
    pub encode_ms: f64,
}

/// One recipe per independent GPU dispatch. Jointless surfaces are intended
/// for modeled masonry or glazed pottery, where the geometry supplies edges.
#[derive(Clone, Copy)]
pub struct Recipe<'a> {
    pub preset: &'a str,
    pub size: u32,
    pub seed: u32,
    pub jointless: bool,
    pub quarter_turns: u32,
}

pub fn generate_timed(preset: &str, size: u32, seed: u32) -> Result<(Maps, Timings)> {
    let recipe = Recipe {
        preset,
        size,
        seed,
        jointless: false,
        quarter_turns: 0,
    };
    Ok(generate_group(&[recipe])?.remove(0))
}

/// Keep at most two transfers and sets of encoders in flight. The command
/// packs each group before requesting the next, even for a whole scene.
pub fn generate_group(recipes: &[Recipe<'_>]) -> Result<Vec<(Maps, Timings)>> {
    ensure!(
        (1..=2).contains(&recipes.len()),
        "expected one or two recipes"
    );
    let mut jobs = Vec::new();
    for &recipe in recipes {
        let kind = PRESETS
            .iter()
            .position(|&s| s == recipe.preset)
            .with_context(|| format!("unknown material preset: {}", recipe.preset))?;
        ensure!(
            (1..=4096).contains(&recipe.size),
            "material size must be in 1..=4096"
        );
        jobs.push((recipe, kind as u32));
    }
    static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
    let mut lock = GPU
        .lock()
        .map_err(|_| anyhow::anyhow!("material GPU lock poisoned"))?;
    if lock.is_none() {
        *lock = Some(Gpu::new().context("initializing material GPU")?);
    }
    let gpu = lock.as_ref().unwrap();
    // Each lane owns its query set and resolve buffer: in particular a
    // concurrent pass must never reset the other lane's in-flight queries.
    let run = |lane: usize, (recipe, kind): (Recipe<'_>, u32)| {
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = gpu.run(lane, recipe, kind);
        if let Some(e) = pollster::block_on(scope.pop()) {
            anyhow::bail!("{e}");
        }
        result
    };
    if jobs.len() == 1 {
        return Ok(vec![run(0, jobs[0])?]);
    }
    thread::scope(|s| {
        let first = s.spawn(|| run(0, jobs[0]));
        let second = run(1, jobs[1]);
        Ok(vec![
            first
                .join()
                .map_err(|_| anyhow::anyhow!("material worker panic"))??,
            second?,
        ])
    })
}
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: String,
    pipeline: wgpu::ComputePipeline,
    clock: Option<[(wgpu::QuerySet, Buffer); 2]>,
}

fn buffer(device: &wgpu::Device, size: u64, usage: Usage) -> Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage,
        mapped_at_creation: false,
    })
}

impl Gpu {
    fn new() -> Result<Self> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
        #[cfg(windows)]
        if let Some(compiler) = wgpu::Dx12Compiler::from_env() {
            desc.backend_options.dx12.shader_compiler = compiler;
        }
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        let features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: features,
                ..Default::default()
            }))?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("material"),
            source: wgpu::ShaderSource::Wgsl(include_str!("material.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("material"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            anyhow::bail!("{e}");
        }
        let clock = (!features.is_empty()).then(|| {
            std::array::from_fn(|_| {
                (
                    device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: None,
                        ty: wgpu::QueryType::Timestamp,
                        count: 2,
                    }),
                    buffer(&device, 256, Usage::QUERY_RESOLVE | Usage::COPY_SRC),
                )
            })
        });
        Ok(Self {
            device,
            queue,
            adapter: format!("{} ({})", info.name, info.backend),
            pipeline,
            clock,
        })
    }

    fn run(&self, lane: usize, recipe: Recipe<'_>, kind: u32) -> Result<(Maps, Timings)> {
        let Recipe {
            size,
            seed,
            jointless,
            quarter_turns,
            ..
        } = recipe;
        let d = &self.device;
        let clock = self.clock.as_ref().map(|pair| &pair[lane]);
        let period = (size - 1).max(1);
        let params = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[
                size,
                seed,
                kind,
                period,
                u32::from(jointless),
                quarter_turns,
            ]),
            usage: Usage::UNIFORM,
        });
        // At most 48 MiB per binding, 144 MiB total results plus one staging copy.
        let stride = u64::from(size.next_multiple_of(4) * size);
        let planes = [3, 3, 1, 1, 1]
            .map(|channels| buffer(d, stride * channels, Usage::STORAGE | Usage::COPY_SRC));
        let offset = (stride * 9).next_multiple_of(8);
        let staging = buffer(d, offset + 16, Usage::COPY_DST | Usage::MAP_READ);
        let entries = std::iter::once(&params)
            .chain(&planes)
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("material"),
                timestamp_writes: clock.map(|(q, _)| wgpu::ComputePassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(size.div_ceil(16), size.div_ceil(12), 1);
        }
        let mut dest = 0;
        for plane in &planes {
            enc.copy_buffer_to_buffer(plane, 0, &staging, dest, plane.size());
            dest += plane.size();
        }
        if let Some((queries, resolve)) = clock {
            enc.resolve_query_set(queries, 0..2, resolve, 0);
            enc.copy_buffer_to_buffer(resolve, 0, &staging, offset, 16);
        }
        let submitted = self.queue.submit([enc.finish()]);
        let slice = staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(wgpu::PollType::Wait {
            submission_index: Some(submitted),
            timeout: Some(Duration::from_secs(120)),
        })?;
        rx.recv_timeout(Duration::from_secs(5))??;
        let view = slice.get_mapped_range()?;
        let kernel_ms = clock.and_then(|_| {
            let ticks: &[u64] = bytemuck::cast_slice(&view[offset as usize..]);
            Some(
                ticks[1].checked_sub(ticks[0])? as f64
                    * self.queue.get_timestamp_period() as f64
                    * 1e-6,
            )
        });
        let start = Instant::now();
        let maps = encode(&view[..dest as usize], size, stride as usize)?;
        let encode_ms = start.elapsed().as_secs_f64() * 1e3;
        drop(view);
        staging.unmap();
        Ok((
            maps,
            Timings {
                adapter: self.adapter.clone(),
                kernel_ms,
                encode_ms,
            },
        ))
    }
}

fn encode(data: &[u8], size: u32, stride: usize) -> Result<Maps> {
    let (albedo, rest) = data.split_at(stride * 3);
    let (normal, rest) = rest.split_at(stride * 3);
    let (height, rest) = rest.split_at(stride);
    let (roughness, metallic) = rest.split_at(stride);
    let png = |plane: &[u8], color: png::ColorType, srgb: bool| -> Result<Vec<u8>> {
        // Non-multiple-of-four sizes have up to three padding pixels per row.
        // Standard 1K/2K/4K maps encode directly from the mapped GPU buffer.
        let width = size as usize;
        let tight;
        let raw = if width.is_multiple_of(4) {
            plane
        } else {
            let pitch = plane.len() / width;
            let row = width * color.samples();
            tight = plane
                .chunks_exact(pitch)
                .flat_map(|r| &r[..row])
                .copied()
                .collect::<Vec<_>>();
            &tight
        };
        let mut out = Vec::with_capacity(raw.len() + 65536);
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        // Noisy RGB planes take longer to compress than to transfer.
        enc.set_compression(if color == png::ColorType::Rgb {
            png::Compression::NoCompression
        } else {
            png::Compression::Fastest
        });
        if srgb {
            enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        }
        let mut w = enc.write_header()?;
        w.write_image_data(raw)?;
        w.finish()?;
        Ok(out)
    };
    thread::scope(|s| {
        use png::ColorType::{Grayscale, Rgb};
        let threads = [
            s.spawn(|| png(albedo, Rgb, true)),
            s.spawn(|| png(normal, Rgb, false)),
            s.spawn(|| png(height, Grayscale, false)),
            s.spawn(|| png(roughness, Grayscale, false)),
            s.spawn(|| png(metallic, Grayscale, false)),
        ];
        let [albedo, normal, height, roughness, metallic] =
            threads.map(|t| t.join().map_err(|_| anyhow::anyhow!("PNG encoder panic"))?);
        Ok(Maps {
            albedo: albedo?,
            normal: normal?,
            height: height?,
            roughness: roughness?,
            metallic: metallic?,
        })
    })
}
