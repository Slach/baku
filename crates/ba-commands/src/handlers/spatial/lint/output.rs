use super::{CommandContext, CommandError, Value, json, validation};
use crate::HandlerRegistry;
use image::{Rgba, RgbaImage};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    path::Path,
};

pub(super) fn write(
    ctx: &mut CommandContext<'_>,
    path: &Path,
    bytes: &[u8],
) -> Result<(), CommandError> {
    let failed = |e: std::io::Error| validation(format!("Writing {}: {e}", path.display()));
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(failed)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(failed)?;
    file.write_all(bytes).map_err(failed)?;
    let tracked = ctx
        .state
        .before_file_write(path, ctx.config.file_rollback_max_bytes)?;
    let result = file.persist(path);
    if let Some(key) = tracked {
        ctx.state.after_file_write(&key);
    }
    result.map_err(|e| failed(e.error))?;
    Ok(())
}

fn highlight(image: &RgbaImage, row: &Value) -> RgbaImage {
    let (w, h) = image.dimensions();
    let [x, y, r, b] = std::array::from_fn(|i| {
        let size = if i % 2 == 0 { w } else { h };
        let full = row["resolution"][i % 2].as_f64().unwrap_or(1.).max(1.);
        let pixel = row["bbox_px"][i].as_f64().unwrap_or(0.) / full * size as f64;
        (pixel.round() as u32).min(size - 1)
    });
    let padding = ((r - x).max(b - y) / 4).max(24);
    let (left, top) = (x.saturating_sub(padding), y.saturating_sub(padding));
    let mut crop = image::imageops::crop_imm(
        image,
        left,
        top,
        (r + padding + 1).min(w) - left,
        (b + padding + 1).min(h) - top,
    )
    .to_image();
    let ink = Rgba([255, 60, 30, 255]);
    for i in x..=r {
        crop.put_pixel(i - left, y - top, ink);
        crop.put_pixel(i - left, b - top, ink);
    }
    for j in y..=b {
        crop.put_pixel(x - left, j - top, ink);
        crop.put_pixel(r - left, j - top, ink);
    }
    crop
}

pub(super) fn crops(
    ctx: &mut CommandContext<'_>,
    dir: &str,
    rows: &mut [Value],
) -> Result<(), CommandError> {
    // A crossing can be intentional and a mirrored island can be correct.
    // A buried object is not visible; a missing UV has no local crop.
    let mut groups = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        if row["visible"] == true && (row["kind"] == "clipping" || row["severity"] == "warning") {
            groups
                .entry(row["frame"].as_i64().unwrap())
                .or_insert_with(Vec::new)
                .push(i);
        }
    }
    if groups.is_empty() {
        return Ok(());
    }
    let tmp = tempfile::tempdir().map_err(|e| validation(e.to_string()))?;
    let path = tmp.path().join("frame.png");
    let handlers = HandlerRegistry::new();
    for (frame, indices) in groups {
        let first = &rows[indices[0]];
        let w = first["resolution"][0].as_f64().unwrap_or(1.);
        let h = first["resolution"][1].as_f64().unwrap_or(1.);
        let scale = (1280. / w.max(h)).min(1.);
        let opts = json!({"path":path,"frame":frame,"camera":first["camera"],"samples":2,"engine":"CYCLES","device":"CPU","attach":"none","file_format":"PNG",
            "width":(w*scale).round().max(4.) as u32,"height":(h*scale).round().max(4.) as u32});
        handlers.dispatch(
            "render.frame",
            &opts,
            ctx.engine,
            ctx.state,
            ctx.config,
            ctx.registry,
        )?;
        let image = image::open(&path)
            .map_err(|e| validation(e.to_string()))?
            .into_rgba8();
        for i in indices {
            let crop = highlight(&image, &rows[i]);
            let mut bytes = Cursor::new(vec![]);
            crop.write_to(&mut bytes, image::ImageFormat::Png)
                .map_err(|e| validation(e.to_string()))?;
            let file = Path::new(dir).join(format!("lint-{frame}-{i}.png"));
            write(ctx, &file, bytes.get_ref())?;
            rows[i]["crop"] = json!(file);
        }
    }
    Ok(())
}
