//! Evaluated triangle snapshots exported by Baku. All planes are in metres.
//! The input is intentionally data only (LE float32, fixed topology).
use anyhow::{Context, Result, ensure};
use ba_hair_gpu::Surface;
use glam::Vec3;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
#[derive(Deserialize)]
struct Shape {
    count: usize,
    tri: usize,
}
#[derive(Deserialize)]
struct Layout {
    shapes: Vec<Shape>,
    frames: Vec<Vec<[f32; 16]>>,
}
pub struct Track {
    pub samples: Vec<Surface>,
    pub sha256: String,
}
fn array<T: bytemuck::Pod>(path: &Path, hash: &mut Sha256, n: usize) -> Result<Vec<T>> {
    let src = fs::read(path).with_context(|| path.display().to_string())?;
    ensure!(
        src.len() == n * size_of::<T>(),
        "invalid geometry data: {}",
        path.display()
    );
    hash.update(&src);
    Ok(bytemuck::pod_collect_to_vec(&src))
}
impl Track {
    pub fn read(folder: &Path, count: usize, rate: f32, center: Vec3) -> Result<Self> {
        let raw = fs::read(folder.join("meshes.json"))?;
        let layout: Layout = serde_json::from_slice(&raw)?;
        ensure!(
            !layout.shapes.is_empty() && layout.frames.len() == count,
            "wrong surface track length"
        );
        let mut sha = Sha256::new();
        sha.update(raw);
        let faces: Vec<Vec<[u32; 3]>> = layout
            .shapes
            .iter()
            .enumerate()
            .map(|(j, s)| {
                ensure!(
                    s.count <= 8_000_000 && s.tri <= 16_000_000,
                    "oversized surface"
                );
                let indices =
                    array::<[u32; 3]>(&folder.join(format!("{j}-top.bin")), &mut sha, s.tri)?;
                ensure!(
                    indices.iter().flatten().all(|&v| (v as usize) < s.count),
                    "invalid triangle index"
                );
                Ok(indices)
            })
            .collect::<Result<_>>()?;
        let mut prior = vec![Vec::<Vec3>::new(); faces.len()];
        let mut samples = vec![];
        for (f, matrices) in layout.frames.iter().enumerate() {
            ensure!(matrices.len() == faces.len(), "topology changed");
            let mut map = Surface::new(center.x - 0.288, center.z - 0.524, 0.002, 289, 321)?;
            for (j, m) in matrices.iter().enumerate() {
                let vertices = array::<[f32; 3]>(
                    &folder.join(format!("{j}-{}.bin", f + 1)),
                    &mut sha,
                    layout.shapes[j].count,
                )?;
                let co: Vec<_> = vertices
                    .into_iter()
                    .map(|[x, y, z]| {
                        let row = |i: usize| m[i] * x + m[i + 1] * y + m[i + 2] * z + m[i + 3];
                        Vec3::new(row(0), row(4), row(8))
                    })
                    .collect();
                ensure!(
                    co.iter().all(|p| p.is_finite()),
                    "non-finite evaluated surface"
                );
                for t in &faces[j] {
                    let p = t.map(|i| co[i as usize]);
                    if p.iter().all(|v| v.z < center.z - 0.53)
                        || p.iter().all(|v| v.y < center.y + 0.035)
                    {
                        continue;
                    }
                    let speed = if f > 0 {
                        t.map(|i| (co[i as usize] - prior[j][i as usize]) * rate)
                    } else {
                        [Vec3::ZERO; 3]
                    };
                    map.stamp(p, speed);
                }
                prior[j] = co;
            }
            ensure!(
                map.field.iter().any(|p| p[0] > -500.),
                "empty garment chart"
            );
            samples.push(map);
        }
        Ok(Self {
            samples,
            sha256: format!("{:x}", sha.finalize()),
        })
    }
}
