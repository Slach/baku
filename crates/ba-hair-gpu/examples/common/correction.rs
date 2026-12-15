//! Compact per-edge contact residuals, outside the GPU solve clock.
use anyhow::{Result, ensure};
use ba_hair_gpu::PointCache;
use glam::Vec3;
use serde_json::json;
use std::{
    collections::BTreeSet,
    io::{BufWriter, Write},
    path::Path,
};
use tempfile::NamedTempFile;
#[derive(Default)]
pub struct ContactMap {
    pub slots: Vec<usize>,
    pub samples: Vec<Vec3>,
    pub indices: Vec<u32>,
}
impl ContactMap {
    pub fn compress(frames: &[Vec<(u32, Vec3)>], points: usize) -> Self {
        let ids: BTreeSet<_> = frames.iter().flat_map(|v| v.iter().map(|r| r.0)).collect();
        let mut slots = vec![0; points];
        for (i, &id) in ids.iter().enumerate() {
            slots[id as usize] = i + 1;
        }
        let mut samples = vec![Vec3::ZERO; frames.len() * (ids.len() + 1)];
        for (f, data) in frames.iter().enumerate() {
            for &(k, delta) in data {
                samples[f * (ids.len() + 1) + slots[k as usize]] = delta;
            }
        }
        Self {
            slots,
            samples,
            indices: ids.into_iter().collect(),
        }
    }
    pub fn offset(&self, frame: usize, index: usize) -> Vec3 {
        if self.slots.is_empty() {
            return Vec3::ZERO;
        }
        self.samples[frame * (self.indices.len() + 1) + self.slots[index]]
    }
    pub fn publish(&self, path: &Path, frames: usize) -> Result<()> {
        let dir = path.parent().unwrap();
        let index = path.with_extension("slide.idx");
        let output = path.with_extension("slide.pc2");
        let descriptor = path.with_extension("slide.json");
        ensure!(
            !index.exists() && !output.exists() && !descriptor.exists(),
            "refusing to overwrite corrections"
        );
        let mut keys = NamedTempFile::new_in(dir)?;
        let bytes = bytemuck::cast_slice(&self.indices);
        keys.write_all(bytes)?;
        let cache = NamedTempFile::new_in(dir)?;
        let count = self.indices.len() + 1;
        let mut stream =
            PointCache::new_points(BufWriter::new(cache.reopen()?), count, frames as u32)?;
        for chunk in self.samples.chunks_exact(count) {
            stream.write_frame(&chunk.iter().map(|p| p.to_array()).collect::<Vec<_>>())?;
        }
        stream.finish()?;
        let mut header = NamedTempFile::new_in(dir)?;
        let info = json!({"schema":"baku.slide/1","keys":crate::digest::digest(keys.path())?,"points":count,
   "directions":crate::digest::digest(cache.path())?,"driver":crate::digest::digest(&path.with_extension("frames.pc2"))?,
   "request":crate::digest::digest(path)?});
        serde_json::to_writer(&mut header, &info)?;
        keys.persist_noclobber(index)?;
        cache.persist_noclobber(output)?;
        header.persist_noclobber(descriptor)?;
        Ok(())
    }
}
