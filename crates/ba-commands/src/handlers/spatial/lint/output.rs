use super::{CommandContext, CommandError, Value, json, validation};
use crate::HandlerRegistry;
use crate::handlers::{render::window, scene::rna_opt};
use image::{Rgba, RgbaImage};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    path::Path,
};

pub(super) fn stage(path: &Path) -> Result<tempfile::NamedTempFile, CommandError> {
    let failed = |e: std::io::Error| validation(format!("Writing {}: {e}", path.display()));
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(failed)?;
    tempfile::NamedTempFile::new_in(parent).map_err(failed)
}

pub(super) fn publish(
    ctx: &mut CommandContext<'_>,
    path: &Path,
    file: tempfile::NamedTempFile,
) -> Result<(), CommandError> {
    let failed = |e: std::io::Error| validation(format!("Writing {}: {e}", path.display()));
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

fn highlight(
    image: &RgbaImage,
    row: &Value,
    canvas: [u32; 2],
    rect: [u32; 4],
) -> Option<RgbaImage> {
    let (w, h) = image.dimensions();
    let local = |i: usize| {
        let axis = i % 2;
        let full = row["resolution"][axis].as_f64().unwrap_or(1.).max(1.);
        row["bbox_px"][i].as_f64().unwrap_or(0.) / full * f64::from(canvas[axis])
            - f64::from(rect[axis])
    };
    if local(2) < 0.
        || local(3) < 0.
        || local(0) >= f64::from(rect[2])
        || local(1) >= f64::from(rect[3])
    {
        return None;
    }
    let [x, y, r, b] = std::array::from_fn(|i| {
        let size = if i % 2 == 0 { w } else { h };
        let pixel = local(i) / f64::from(rect[2 + i % 2]) * f64::from(size);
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
    Some(crop)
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
        let canvas = [w, h].map(|v| (v * scale).round().max(4.) as u32);
        let border = window::border(ctx.engine).filter(|_| {
            rna_opt(ctx.engine, "scene.render.use_crop_to_border") == Some(json!(true))
        });
        let rect = window::render_window(canvas, border.unwrap_or([0., 0., 1., 1.]))
            .map_err(|e| validation(e.to_string()))?;
        let opts = json!({"path":path,"frame":frame,"camera":first["camera"],"samples":2,"engine":"CYCLES","device":"CPU","attach":"none","file_format":"PNG",
            "width":canvas[0],"height":canvas[1]});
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
            let Some(crop) = highlight(&image, &rows[i], canvas, rect) else {
                continue;
            };
            let mut bytes = Cursor::new(vec![]);
            crop.write_to(&mut bytes, image::ImageFormat::Png)
                .map_err(|e| validation(e.to_string()))?;
            let file = Path::new(dir).join(format!("lint-{frame}-{i}.png"));
            let mut tmp = stage(&file)?;
            tmp.write_all(bytes.get_ref())
                .map_err(|e| validation(format!("Writing {}: {e}", file.display())))?;
            publish(ctx, &file, tmp)?;
            rows[i]["crop"] = json!(file);
        }
    }
    Ok(())
}
