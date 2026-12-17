//! Warm device, wall time includes submission, readback and all five PNGs.
use ba_material_gpu::generate_timed;
use std::{io::Cursor, time::Instant};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let preset = args.next().unwrap_or_else(|| "wet_asphalt".into());
    let rounds: usize = args.next().unwrap_or_else(|| "5".into()).parse()?;
    anyhow::ensure!(rounds > 0, "rounds must be positive");
    let seed: u32 = args.next().unwrap_or_else(|| "42".into()).parse()?;
    let sizes = match args.next() {
        Some(n) => vec![n.parse()?],
        None => vec![2048, 4096],
    };
    let (_, info) = generate_timed(&preset, 256, seed)?;
    println!("{} {preset} seed={seed} n={rounds} median ms", info.adapter);
    for size in sizes {
        let mut kernel = Vec::new();
        let mut encode = Vec::new();
        let mut wall = Vec::new();
        let mut bytes = 0;
        for round in 0..rounds {
            let start = Instant::now();
            let (m, t) = generate_timed(&preset, size, seed)?;
            wall.push(start.elapsed().as_secs_f64() * 1e3);
            encode.push(t.encode_ms);
            kernel.extend(t.kernel_ms);
            bytes = m.albedo.len()
                + m.roughness.len()
                + m.normal.len()
                + m.height.len()
                + m.metallic.len();
            if round + 1 == rounds {
                // Hash decoded texels after timing so comparisons do not depend
                // on platform-specific PNG compression or metadata.
                for (name, png) in [
                    ("albedo", m.albedo),
                    ("roughness", m.roughness),
                    ("normal", m.normal),
                    ("height", m.height),
                    ("metallic", m.metallic),
                ] {
                    let mut reader = png::Decoder::new(Cursor::new(png)).read_info()?;
                    let mut raw = vec![0; reader.output_buffer_size().unwrap()];
                    reader.next_frame(&mut raw)?;
                    println!("{size} {name} blake3={}", blake3::hash(&raw));
                }
            }
        }
        let median = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            if v.is_empty() {
                return "n/a".to_string();
            }
            format!("{:.3}", (v[(v.len() - 1) / 2] + v[v.len() / 2]) * 0.5)
        };
        println!(
            "{size} kernel={} encode={} e2e={} bytes={bytes}",
            median(kernel),
            median(encode),
            median(wall)
        );
    }
    Ok(())
}
