//! Resolve inputs under the caller's file policy. Only the private staging
//! directory is passed to Blender: the bytes we pack are the bytes we checked.
use super::{Arg, BTreeMap, CommandContext, CommandError, Mask, R, Rna, Spec, failed, invalid};
use crate::handlers::{asset::unit_scale_cm, bake_geometry, command_files::Files};
use ba_bake_gpu::{Map, Settings, Triangle};
use blender_sys::rna;
use glam::{DVec2, Mat3, Vec2, Vec3};
use std::path::Path;

#[cfg(test)]
mod tests;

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

    masks(ctx, spec, has_uv, &mut bytes)?;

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

// Shared edges and vertices are legal. A separating edge of either triangle
// rules out positive-area overlap, regardless of winding. Test in f64 so a
// shared edge between f32 UVs does not turn into a tiny sliver.
fn overlaps(a: [DVec2; 3], b: [DVec2; 3]) -> bool {
    let separated = |p: [DVec2; 3], q: [DVec2; 3]| {
        let sign = (p[1] - p[0]).perp_dot(p[2] - p[0]).signum();
        (0..3).any(|i| {
            let edge = p[(i + 1) % 3] - p[i];
            q.iter().all(|&v| sign * edge.perp_dot(v - p[i]) <= 0.)
        })
    };
    !separated(a, b) && !separated(b, a)
}

/// A tiled surface UV can be fine for the source PBR maps but not for a
/// single self-bake atlas. Check every face, not just total raster coverage.
fn atlas_usable(mesh: &[Triangle], size: u32) -> bool {
    // Bin by UV bounds, no finer than the baker's 8x8 tiles.
    let side = mesh.len().isqrt().clamp(1, size.div_ceil(8) as usize);
    let mut bins = vec![Vec::<usize>::new(); side * side];
    let mut refs = 0;
    let mut comparisons = 0usize;
    for (i, tri) in mesh.iter().enumerate() {
        let uv = tri.corners.map(|c| Vec2::from(c.uv));
        if uv
            .iter()
            .any(|p| !p.cmpge(Vec2::ZERO).all() || !p.cmple(Vec2::ONE).all())
        {
            return false;
        }
        let points = uv.map(|v| v.as_dvec2());
        if (points[1] - points[0]).perp_dot(points[2] - points[0]) == 0. {
            return false;
        }
        // A triangle can also collapse in the baker's top-down raster precision.
        let [a, b, c] = uv.map(|v| Vec2::new(v.x, 1. - v.y) * size as f32);
        if (b - a).perp_dot(c - a) == 0. {
            return false;
        }
        let cell = |x: f32| ((x * side as f32) as usize).min(side - 1);
        let min = uv[0].min(uv[1]).min(uv[2]);
        let max = uv[0].max(uv[1]).max(uv[2]);
        for y in cell(min.y)..=cell(max.y) {
            for x in cell(min.x)..=cell(max.x) {
                let bin = &mut bins[y * side + x];
                // Many tiny disjoint triangles can land in a single bin.
                // Bound comparisons as well as memory on adversarial atlases.
                comparisons += bin.len();
                if comparisons > 16_000_000 {
                    return false;
                }
                if bin.iter().any(|&j| {
                    overlaps(points, mesh[j].corners.map(|c| Vec2::from(c.uv).as_dvec2()))
                }) {
                    return false;
                }
                // Bound the temporary index like ba_bake_gpu::geometry.
                refs += 1;
                if refs >= 16_000_000 {
                    return false;
                }
                bin.push(i);
            }
        }
    }
    !mesh.is_empty()
}

fn world_basis(name: &str) -> Rna<Mat3> {
    let ctx = R::context()?;
    let scene = ctx.ptr("scene")?;
    let object = scene
        .ptr("objects")?
        .named(name)?
        .ok_or("missing mask object")?;
    let graph = ctx.call("evaluated_depsgraph_get", &[])?;
    let world = object
        .call("evaluated_get", &[graph])?
        .matrix("matrix_world")?;
    // Center the bake at the object origin: translation cannot affect
    // self-occlusion and large world offsets lose precision in f32.
    Ok(Mat3::from_mat4(world) * (unit_scale_cm(scene) / 100.) as f32)
}

fn transform_mesh(mesh: &mut [Triangle], basis: Mat3) -> Result<(), CommandError> {
    if !basis.is_finite() || basis.determinant() == 0. {
        return Err(invalid(
            "geometry masks need an invertible object transform",
        ));
    }
    let normals = basis.inverse().transpose();
    for corner in mesh.iter_mut().flat_map(|tri| &mut tri.corners) {
        corner.position = (basis * Vec3::from(corner.position)).into();
        corner.normal = (normals * Vec3::from(corner.normal)).normalize().into();
    }
    Ok(())
}

fn masks(
    ctx: &CommandContext<'_>,
    spec: &Spec,
    has_uv: bool,
    bytes: &mut Maps,
) -> Result<(), CommandError> {
    let uses = |mask| spec.layers.iter().any(|layer| layer.mask == mask);
    let curvature = uses(Mask::Curvature) || uses(Mask::Cavity);
    let explicit = curvature || uses(Mask::Ao);
    let unusable = || {
        if explicit {
            Err(invalid(
                "curvature, cavity and ao layers require a mesh with non-overlapping, non-degenerate UVs in [0,1]",
            ))
        } else {
            // No curvature image selects the graph's procedural noise branch.
            Ok(())
        }
    };
    if !explicit && spec.wear == 0. && spec.grime == 0. {
        return Ok(());
    }
    let Some(name) = spec.object.as_deref().filter(|_| has_uv) else {
        return unusable();
    };
    let (mut mesh, _, _) = bake_geometry::geometry(ctx.engine, name, None, None)?;
    if !atlas_usable(&mesh, spec.size()) {
        return unusable();
    }
    transform_mesh(&mut mesh, world_basis(name).map_err(failed)?)?;
    let mut maps = Vec::new();
    if curvature || spec.wear > 0. || spec.grime > 0. {
        maps.push(Map::Curvature);
    }
    if uses(Mask::Ao) || spec.grime > 0. {
        maps.push(Map::Ao);
    }
    let settings = Settings {
        resolution: spec.size(),
        maps,
        ..Default::default()
    };
    let bake = match ba_bake_gpu::bake(&mesh, None, None, &settings) {
        Ok(bake) => bake,
        Err(e) if e.is::<ba_bake_gpu::NoCoverage>() => return unusable(),
        Err(e) => return Err(failed(format!("geometry masks: {e:#}"))),
    };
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
    Ok(())
}

// The tag stores the content key, not Blender's final name. Blender appends
// .001 etc. when the key already names a user image or a modified older map.
// Suffixes can have holes, including the unsuffixed name itself.
fn managed_key(image: R) -> Rna<Option<String>> {
    let name = image.string("name")?;
    if !name.starts_with("BA_") || image.opt("library")?.is_some() {
        return Ok(None);
    }
    let key = match name.rsplit_once('.') {
        Some((base, suffix)) if suffix.len() >= 3 && suffix.bytes().all(|b| b.is_ascii_digit()) => {
            base
        }
        _ => &name,
    };
    Ok(rna::idprop_get(image.0, TAG)
        .is_ok_and(|v| v.tag == rna::STRING && v.text() == key)
        .then(|| key.to_owned()))
}

pub(super) fn pack(bytes: Maps, created: &mut Vec<R>) -> Rna<BTreeMap<String, R>> {
    let mut result = BTreeMap::new();
    if bytes.is_empty() {
        return Ok(result);
    }
    let images = R::data()?.ptr("images")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut managed = BTreeMap::<String, Vec<R>>::new();
    for image in images.items()? {
        if let Some(key) = managed_key(image)? {
            managed.entry(key).or_default().push(image);
        }
    }
    'maps: for (key, data) in bytes {
        let color = if key == "albedo" { "sRGB" } else { "Non-Color" };
        let hash = blake3::hash(&data).to_hex();
        let name = format!("BA_{key}_{}", &hash[..24]);
        for &image in managed.get(&name).into_iter().flatten() {
            if !image.boolean("is_dirty")?
                && image.opt("packed_file")?.is_some()
                && image.ptr("colorspace_settings")?.string("name")? == color
            {
                result.insert(key, image);
                continue 'maps;
            }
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
            && managed_key(image)?.is_some()
        {
            found.insert(image.0.to_bits(), image);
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
