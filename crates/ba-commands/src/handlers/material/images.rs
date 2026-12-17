//! Resolve inputs under the caller's file policy. Only the private staging
//! directory is passed to Blender: the bytes we pack are the bytes we checked.
use super::{Arg, BTreeMap, CommandContext, CommandError, Mask, R, Rna, Spec, failed, invalid};
use crate::handlers::{bake_geometry, command_files::Files};
use ba_bake_gpu::{Map, Settings};
use blender_sys::rna;
use std::path::Path;

type Maps = BTreeMap<String, Vec<u8>>;
const TAG: &str = "ba_material_image";

pub(super) fn prepare(
    ctx: &CommandContext<'_>,
    spec: &Spec,
    has_uv: bool,
) -> Result<Maps, CommandError> {
    let mut bytes = Maps::new();
    let files = Files::current();
    for (key, value) in &spec.images {
        if !matches!(
            key.as_str(),
            "albedo" | "roughness" | "normal" | "height" | "metallic"
        ) {
            return Err(invalid(format!("unknown image channel '{key}'")));
        }
        let path = files.path(Path::new(value), false)?;
        let data = files.read(&path).map_err(invalid)?;
        image::guess_format(&data)
            .map_err(|_| invalid(format!("unrecognized {key} image: '{value}'")))?;
        bytes.insert(key.clone(), data);
    }

    // Self-bake height is always neutral (no high mesh). Height and normal_z
    // therefore use generated Z and world normal Z.
    let uses = |mask| spec.layers.iter().any(|layer| layer.mask == mask);
    let mut maps = Vec::new();
    if uses(Mask::Curvature)
        || uses(Mask::Cavity)
        || (has_uv && (spec.wear > 0. || spec.grime > 0.))
    {
        maps.push(Map::Curvature);
    }
    if uses(Mask::Ao) || (has_uv && spec.grime > 0.) {
        maps.push(Map::Ao);
    }
    if !maps.is_empty() {
        let name = spec.object.as_deref().ok_or_else(|| {
            invalid("curvature, cavity and ao layers require a mesh object with UVs")
        })?;
        let (mesh, _, _) = bake_geometry::geometry(ctx.engine, name, None, None)?;
        let settings = Settings {
            resolution: spec.size(),
            maps,
            ..Default::default()
        };
        let bake = ba_bake_gpu::bake(&mesh, None, None, &settings)
            .map_err(|e| failed(format!("geometry masks: {e:#}")))?;
        if bake.metrics.covered == 0 {
            return Err(invalid(
                "geometry masks need non-degenerate UVs in the unit square",
            ));
        }
        let dir = tempfile::tempdir().map_err(failed)?;
        let paths: Vec<_> = settings
            .maps
            .iter()
            .map(|m| dir.path().join(format!("{}.png", m.name())))
            .collect();
        bake.write(&paths).map_err(failed)?;
        for (map, path) in settings.maps.iter().zip(paths) {
            bytes.insert(map.name().into(), std::fs::read(path).map_err(failed)?);
        }
    }

    if let Some(preset) = &spec.preset {
        let maps = ba_material_gpu::generate(preset, spec.size(), spec.seed)
            .map_err(|e| failed(format!("preset '{preset}': {e:#}")))?;
        for (key, data) in [
            ("albedo", maps.albedo),
            ("roughness", maps.roughness),
            ("normal", maps.normal),
            ("height", maps.height),
            ("metallic", maps.metallic),
        ] {
            bytes.entry(key.into()).or_insert(data);
        }
    }
    Ok(bytes)
}

fn tagged(image: R, name: &str) -> bool {
    rna::idprop_get(image.0, TAG).is_ok_and(|v| v.tag == rna::STRING && v.text() == name)
}

pub(super) fn pack(bytes: Maps, created: &mut Vec<R>) -> Rna<BTreeMap<String, R>> {
    let mut result = BTreeMap::new();
    if bytes.is_empty() {
        return Ok(result);
    }
    let images = R::data()?.ptr("images")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    for (key, data) in bytes {
        let color = if key == "albedo" { "sRGB" } else { "Non-Color" };
        let hash = blake3::hash(&data).to_hex();
        let name = format!("BA_{key}_{}", &hash[..24]);
        if let Some(image) = images.named(&name)?
            && tagged(image, &name)
            && !image.boolean("is_dirty")?
            && image.opt("packed_file")?.is_some()
            && image.ptr("colorspace_settings")?.string("name")? == color
        {
            result.insert(key, image);
            continue;
        }
        let format = image::guess_format(&data).map_err(|e| e.to_string())?;
        let filename = format!("{name}.{}", format.extensions_str()[0]);
        let path = dir.path().join(&filename);
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        let image = images.make(
            "load",
            &[
                Arg::Str(path.to_str().ok_or("invalid staging path")?),
                Arg::Bool(false),
            ],
        )?;
        created.push(image);
        image.set_str("name", &name)?;
        image.ptr("colorspace_settings")?.set_str("name", color)?;
        if image.array("size")?.iter().any(|&side| side <= 0.) {
            return Err(format!("could not decode {key} image"));
        }
        image.invoke("pack")?;
        if image.opt("packed_file")?.is_none() {
            return Err(format!("could not pack {key} image"));
        }
        image.set_str("filepath_raw", &format!("//{filename}"))?;
        image.custom(TAG, Arg::Str(&name))?;
        result.insert(key, image);
    }
    Ok(result)
}

/// Rebuilding may retire old maps. Only collect our own previous graph's
/// images, once per datablock, and only if no other graph still uses them.
pub(super) fn owned(tree: R) -> Rna<Vec<R>> {
    let mut found = BTreeMap::new();
    for node in tree.ptr("nodes")?.items()? {
        if node.string("bl_idname")? == "ShaderNodeTexImage"
            && let Some(image) = node.opt("image")?
        {
            let name = image.string("name")?;
            if tagged(image, &name) {
                found.insert(name, image);
            }
        }
    }
    Ok(found.into_values().collect())
}

pub(super) fn discard_unused(images: Vec<R>) {
    if let Ok(all) = R::data().and_then(|d| d.ptr("images")) {
        for image in images {
            if image.int("users") == Ok(0) {
                let _ = all.exec("remove", &[Arg::Ptr(image), Arg::Bool(false)]);
            }
        }
    }
}
