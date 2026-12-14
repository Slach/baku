//! Bake one or more JSON cases. Synchronous timings include queue submission,
//! uniform upload, the two dispatches and mapped points, but not validation or disk.
use anyhow::{Context, Result, ensure};
use ba_hair_gpu::{
    Contact, Guide, POINTS, PointCache, Pose, SEGMENTS, Settings, Solver, swept_distance,
    swept_segment,
};
use glam::Vec3;
use serde::Deserialize;
use serde_json::json;
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::Path,
    time::Instant,
};
use tempfile::NamedTempFile;

#[derive(Deserialize)]
struct Input {
    points: Vec<[f32; 3]>,
    frames: Vec<Key>,
    #[serde(default)]
    roll: f32,
    #[serde(default)]
    pre: u32,
    scale: Option<f32>,
    substeps: Option<u32>,
    drag: Option<f32>,
    bend: Option<f32>,
    twist: Option<f32>,
    margin: Option<f32>,
    friction: Option<f32>,
    cohesion: Option<f32>,
}
#[derive(Deserialize)]
struct Key {
    origin: [f32; 3],
    rotation: [f32; 4],
    spheres: Vec<[f32; 4]>,
    wind: [f32; 3],
}
impl From<Key> for Pose {
    fn from(a: Key) -> Pose {
        Pose {
            origin: a.origin,
            rotation: a.rotation,
            spheres: a.spheres,
            wind: a.wind,
        }
    }
}

fn mean(t: &[f64]) -> f64 {
    t.iter().sum::<f64>() / t.len() as f64
}
fn percent(t: &[f64], f: f64) -> f64 {
    let mut s = t.to_vec();
    s.sort_by(f64::total_cmp);
    s[(s.len() as f64 * f).ceil() as usize - 1]
}

fn run(
    path: &Path,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    adapter: &wgpu::AdapterInfo,
    export: bool,
) -> Result<()> {
    let a: Input = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    let scale = a.scale.unwrap_or(1.);
    ensure!(
        scale.is_finite()
            && scale > 0.
            && a.points.len().is_multiple_of(POINTS)
            && !a.frames.is_empty(),
        "invalid sampling"
    );
    let mut settings = Settings::default();
    macro_rules! option {
        ($name:ident) => {
            if let Some(value) = a.$name {
                settings.$name = value;
            }
        };
    }
    option!(substeps);
    option!(bend);
    option!(twist);
    option!(drag);
    option!(margin);
    option!(cohesion);
    option!(friction);
    let guides: Vec<_> = a
        .points
        .as_chunks::<POINTS>()
        .0
        .iter()
        .map(|p| Guide {
            points: *p,
            roll: [a.roll; SEGMENTS],
        })
        .collect();
    let frames: Vec<Pose> = a.frames.into_iter().map(Into::into).collect();
    let started = Instant::now();
    let mut solver = Solver::new(device, queue, &guides, &frames[0], settings)?;
    let mut last = None;
    let mut prev = &frames[0];
    for _ in 0..a.pre {
        last = Some(solver.advance(prev)?);
    }
    let warm = started.elapsed().as_secs_f64() * 1000.;
    let destination = path.with_extension("pc2");
    let temp = if export {
        ensure!(
            !destination.exists(),
            "refusing to replace an existing cache"
        );
        Some(NamedTempFile::new_in(
            path.parent().context("case has no parent")?,
        )?)
    } else {
        None
    };
    let mut file = if let Some(staging) = temp.as_ref() {
        Some(PointCache::new(
            BufWriter::new(staging.reopen()?),
            guides.len(),
            frames.len().try_into().context("too many frames")?,
        )?)
    } else {
        None
    };
    let mut wall = vec![];
    let mut gpu = vec![];
    let mut strain = 0f32;
    let mut extension = 0f32;
    let mut root = 0f32;
    let mut swept_edges = 0u64;
    let mut unresolved = 0u64;
    let mut misses = 0u64;
    let mut swept = 0u64;
    let mut edge_hits = 0u64;
    let mut peak = 0f32;
    let mut fastest = 0f32;
    let mut max_roll = 0f32;
    let mut minimum = 1e6f32;
    let mut spread = 0f32;
    let mut profile = vec![];
    let mut io_ms = 0.;
    // Do not interleave the (comparatively expensive) CPU swept-edge
    // audit with timing. Limit retained frames to a bounded 256 MiB.
    let batch = ((256usize << 20) / (a.points.len() * 16)).clamp(1, 256);
    for poses in frames.chunks(batch) {
        let mut saved = Vec::with_capacity(poses.len());
        for pose in poses {
            let start = Instant::now();
            let frame = solver.advance(pose)?;
            wall.push(start.elapsed().as_secs_f64() * 1000.);
            if let Some(v) = frame.gpu_ms {
                gpu.push(v);
            }
            saved.push(frame);
        }
        for (pose, frame) in poses.iter().zip(saved) {
            let map = Instant::now();
            let offset = |v: &[f32; 4], p: &[f32; 3]| {
                let q = Vec3::from_array(pose.local_point([v[0], v[1], v[2]]));
                ((q - Vec3::from_array(*p)) / scale).to_array()
            };
            if let Some(ref mut stream) = file {
                stream.write_frame(&frame.local_offsets(&guides, pose, scale)?)?;
            }
            io_ms += map.elapsed().as_secs_f64() * 1000.;
            let mut sum = Vec3::ZERO;
            let mut sq = 0.;
            let mut far = 0f32;
            for (g, curve) in frame.vertices.as_chunks::<POINTS>().0.iter().enumerate() {
                let rest = &guides[g].points;
                let mut l0 = 0.;
                let mut l = 0.;
                let mut before = Vec3::ZERO;
                for (i, v) in curve.iter().enumerate() {
                    let p = Vec3::new(v[0], v[1], v[2]);
                    let k = g * POINTS + i;
                    let old = last.as_ref().map_or(p, |f| {
                        let x = f.vertices[k];
                        Vec3::new(x[0], x[1], x[2])
                    });
                    if i == 0 {
                        root = root.max(p.distance(Vec3::from(pose.world_point(rest[0]))));
                    } else {
                        let edge = p.distance(before);
                        let auth = Vec3::from(rest[i - 1]).distance(Vec3::from(rest[i]));
                        strain = strain.max((edge / auth - 1.).abs());
                        l += edge;
                        l0 += auth;
                        max_roll = max_roll.max(v[3].abs());
                    }
                    if i == SEGMENTS {
                        let delta = Vec3::from(offset(v, &rest[i]));
                        far = far.max(delta.length());
                        sum += delta;
                        sq += delta.length_squared();
                    }
                    fastest = fastest.max(p.distance(old));
                    for (b, c) in pose.spheres.iter().enumerate() {
                        let r = c[3];
                        let center = Vec3::new(c[0], c[1], c[2]);
                        let c0 = prev.spheres[b];
                        let dist = swept_distance(
                            old.to_array(),
                            p.to_array(),
                            [c0[0], c0[1], c0[2]],
                            center.to_array(),
                        ) - r;
                        minimum = minimum.min(dist);
                        if dist < -1e-5 {
                            swept += 1;
                        }
                        if p.distance(center) < r - 1e-5 {
                            misses += 1;
                        }
                        if i != 0 {
                            if swept_distance(
                                before.to_array(),
                                p.to_array(),
                                center.to_array(),
                                center.to_array(),
                            ) < r - 1e-5
                            {
                                edge_hits += 1;
                            }
                            let old_a = last.as_ref().map_or(before.to_array(), |f| {
                                let a = f.vertices[k - 1];
                                [a[0], a[1], a[2]]
                            });
                            match swept_segment(
                                [old_a, old.to_array()],
                                [before.to_array(), p.to_array()],
                                [c0[0], c0[1], c0[2]],
                                center.to_array(),
                                r,
                            ) {
                                Contact::Clear => {}
                                Contact::Hit => swept_edges += 1,
                                Contact::Unresolved => unresolved += 1,
                            }
                        }
                    }
                    before = p;
                }
                extension = extension.max((l / l0 - 1.).abs());
            }
            let n = guides.len() as f32;
            let sd = (sq / n - (sum / n).length_squared()).max(0.).sqrt();
            peak = peak.max(far);
            spread = spread.max(sd);
            profile.push([far * 1000., sd * 1000.]);
            last = Some(frame);
            prev = pose;
        }
    }
    if let Some(file) = file {
        file.finish()?;
    }
    let report = json!({
        "name":path.file_stem().unwrap().to_string_lossy(),
        "device":adapter.name,"backend":adapter.backend.to_string(),
        "guides":guides.len(),"segments":SEGMENTS,"points":a.points.len(),"substeps":settings.substeps,
        "pre":a.pre,"warm_ms":warm,"frames":frames.len(),
        "mean_ms":mean(&wall),"median_ms":percent(&wall,0.5),"p95_ms":percent(&wall,0.95),"peak_ms":percent(&wall,1.),
        "gpu_mean_ms":if gpu.is_empty(){None}else{Some(mean(&gpu))},
        "convert_write_ms":io_ms/frames.len() as f64,
        "max_stretch_pct":100.*strain,"max_length_pct":100.*extension,"max_roll_error_deg":max_roll.to_degrees(),
        "root_mm":root*1000.,"max_step_mm":fastest*1000.,"max_tip_mm":peak*1000.,"tip_delta_std_mm":spread*1000.,
        "swept_edges":swept_edges,"unresolved":unresolved,"negative_samples":misses,"swept_knots":swept,"edge_hits":edge_hits,
        "min_swept_mm":if frames[0].spheres.is_empty(){None}else{Some(minimum*1000.)},
        "samples_ms":wall,"gpu_samples_ms":gpu,"profile":profile
    });
    let out = path.with_extension("stats.json");
    serde_json::to_writer_pretty(BufWriter::new(File::create(&out)?), &report)?;
    if let Some(ready) = temp {
        ensure!(
            misses == 0 && swept_edges == 0 && unresolved == 0 && strain < 0.01 && root < 0.0005,
            "unqualified bake: see {}",
            out.display()
        );
        ready.persist_noclobber(&destination)?;
    }
    println!(
        "{}: {} guides {:.3} ms/f, peak segment error {:.5}%, hits {misses}/{swept}/{edge_hits}",
        path.display(),
        guides.len(),
        mean(&wall),
        strain * 100.
    );
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let export = args.first().is_some_and(|x| x == "--pc2");
    ensure!(
        args.len() > usize::from(export),
        "usage: bake [--pc2] case.json ..."
    );
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let inst = wgpu::Instance::new(d);
    let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))?;
    let info = adapter.get_info();
    ensure!(
        info.device_type != wgpu::DeviceType::Cpu,
        "hardware adapter required"
    );
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("guide dynamics"),
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        ..Default::default()
    }))?;
    eprintln!("{} {:?}", info.name, info.backend);
    for s in &args[usize::from(export)..] {
        run(Path::new(s), &device, &queue, &info, export).with_context(|| s.clone())?;
    }
    Ok(())
}
