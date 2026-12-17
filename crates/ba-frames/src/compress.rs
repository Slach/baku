//! Recompress a complete, private Blender PNG while Cycles works on the next
//! frame. Keep the original IHDR, profiles, render stamps and ancillary chunks.
use super::{check_png, read_png};
use anyhow::{Context, Result, ensure};
use std::{io::Write, ops::Range, path::Path};
use tempfile::NamedTempFile;

// Only called on validated PNGs or the result of our own encoder.
fn idat(bytes: &[u8]) -> Result<Range<usize>> {
    let mut offset = 8;
    let mut start = None;
    while let Some(chunk) = bytes.get(offset..) {
        ensure!(chunk.len() >= 12, "truncated PNG");
        let len = u32::from_be_bytes(chunk[..4].try_into()?) as usize;
        ensure!(len <= chunk.len() - 12, "truncated PNG payload");
        if &chunk[4..8] == b"IDAT" {
            start.get_or_insert(offset);
        } else if let Some(start) = start {
            return Ok(start..offset);
        }
        offset += len + 12;
    }
    anyhow::bail!("missing PNG raster")
}

pub fn compress_staged(
    path: &Path,
    size: [u32; 2],
    replace: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    let data = read_png(path)?;
    let image = match check_png(&data, size, true, |_| {})? {
        Some(img) => img,
        // The general decoder handles ancillary chunks after IDAT.
        None if data[24] == 8 && matches!(data[25], 2 | 6) && data[28] == 0 => {
            image::load_from_memory_with_format(&data, image::ImageFormat::Png)?
        }
        None => return Ok(()),
    };
    let png = match image {
        image::DynamicImage::ImageRgb8(img) => ba_imaging::encode_png_rgb8(&img),
        image::DynamicImage::ImageRgba8(img) => ba_imaging::encode_png_rgba8(
            size[0],
            size[1],
            img.as_raw(),
            ba_imaging::PngChannels::Rgba,
        ),
        _ => return Ok(()),
    }
    .map_err(anyhow::Error::msg)?;
    ensure!(png[8..33] == data[8..33], "PNG header changed");
    let original = idat(&data)?;
    let compressed = &png[idat(&png)?];
    if compressed.len() >= original.len() {
        return Ok(());
    }
    let mut file = NamedTempFile::new_in(path.parent().context("missing staging directory")?)?;
    file.write_all(&data[..original.start])?;
    file.write_all(compressed)?;
    file.write_all(&data[original.end..])?;
    file.flush()?;
    file.as_file()
        .set_permissions(std::fs::metadata(path)?.permissions())?;
    let source = file.into_temp_path();
    replace(&source, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_idat_and_rejects_damaged_native_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("frame_0001.png");
        for color in [png::ColorType::Rgb, png::ColorType::Rgba] {
            let mut original = Vec::new();
            let mut enc = png::Encoder::new(&mut original, 640, 360);
            enc.set_color(color);
            enc.set_compression(png::Compression::NoCompression);
            enc.add_text_chunk("Frame".into(), "001".into())?;
            let pixel = [12, 54, 82, 150];
            let values = pixel[..color.samples()].repeat(640 * 360);
            enc.write_header()?.write_image_data(&values)?;
            let end = original.len() - 12;
            // A valid text chunk after IDAT must stay attached to the frame.
            let mut chunk = b"tEXtTime\0stamp".to_vec();
            chunk.extend_from_slice(&crc32fast::hash(&chunk).to_be_bytes());
            original.splice(end..end, 10u32.to_be_bytes().into_iter().chain(chunk));
            std::fs::write(&path, &original)?;
            let perms = std::fs::metadata(&path)?.permissions();
            compress_staged(&path, [640, 360], |a, b| std::fs::rename(a, b))?;
            let encoded = std::fs::read(&path)?;
            assert_eq!(std::fs::metadata(&path)?.permissions(), perms);
            assert!(encoded.len() < original.len());
            let a = idat(&original)?;
            let b = idat(&encoded)?;
            assert_eq!(&original[..a.start], &encoded[..b.start]);
            assert_eq!(&original[a.end..], &encoded[b.end..]);
            assert_eq!(image::load_from_memory(&encoded)?.as_bytes(), values);
            original[a.start + 8] ^= 1;
            std::fs::write(&path, &original)?;
            assert!(compress_staged(&path, [640, 360], |a, b| std::fs::rename(a, b)).is_err());
            assert_eq!(std::fs::read(&path)?, original);
        }
        Ok(())
    }
}
