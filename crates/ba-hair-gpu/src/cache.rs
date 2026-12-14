//! Blender's PC2 mesh-cache format. Geometry Nodes samples the carrier into
//! CURVES. All numeric data is explicitly little-endian and frame-major.
use crate::{Error, MAX_GUIDES, POINTS};
use std::io::Write;

pub struct PointCache<W> {
    out: W,
    count: usize,
    left: u32,
}

impl<W: Write> PointCache<W> {
    pub fn new(mut out: W, guides: usize, frames: u32) -> Result<Self, Error> {
        if !(1..=MAX_GUIDES).contains(&guides) || frames == 0 || frames > i32::MAX as u32 {
            return Err(Error::Invalid("invalid PC2 dimensions"));
        }
        let count = guides * POINTS;
        out.write_all(b"POINTCACHE2\0")?;
        for x in [1u32, count as u32, 0, 1f32.to_bits(), frames] {
            out.write_all(&x.to_le_bytes())?;
        }
        Ok(Self {
            out,
            count,
            left: frames,
        })
    }
    pub fn write_frame(&mut self, values: &[[f32; 3]]) -> Result<(), Error> {
        if self.left == 0
            || values.len() != self.count
            || !values.iter().flatten().all(|v| v.is_finite())
        {
            return Err(Error::Invalid("invalid PC2 frame"));
        }
        #[cfg(target_endian = "little")]
        self.out.write_all(bytemuck::cast_slice(values))?;
        #[cfg(target_endian = "big")]
        for v in values.iter().flatten() {
            self.out.write_all(&v.to_le_bytes())?;
        }
        self.left -= 1;
        Ok(())
    }
    pub fn finish(mut self) -> Result<W, Error> {
        if self.left != 0 {
            return Err(Error::Invalid("incomplete PC2 sequence"));
        }
        self.out.flush()?;
        Ok(self.out)
    }
}
