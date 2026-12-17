//! material.build — native, editable Principled graphs with packed PBR textures.
mod graph;
mod images;

use super::asset::{
    Handles,
    rna::{Arg, R},
};
use crate::{CommandContext, HandlerRegistry};
use ba_protocol::{CommandError, ErrorCode};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Rna<T> = Result<T, String>;
type Color = [f32; 3];

pub fn register(reg: &mut HandlerRegistry) {
    reg.register("material.build", handle);
}

#[derive(Clone, Copy, Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Projection {
    #[default]
    Triplanar,
    Uv,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mask {
    Curvature,
    Cavity,
    Ao,
    Height,
    NormalZ,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    mask: Mask,
    strength: f32,
    color: Option<Color>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    coat: Option<f32>,
    #[serde(default)]
    invert: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    name: String,
    object: Option<String>,
    preset: Option<String>,
    #[serde(default)]
    seed: u32,
    resolution: Option<u32>,
    scale: Option<f32>,
    #[serde(default)]
    projection: Projection,
    #[serde(default)]
    images: BTreeMap<String, String>,
    color: Option<Color>,
    tint: Option<Color>,
    roughness: Option<f32>,
    metallic: Option<f32>,
    #[serde(default)]
    wear: f32,
    #[serde(default)]
    grime: f32,
    #[serde(default)]
    wetness: f32,
    #[serde(default)]
    dust: f32,
    #[serde(default)]
    layers: Vec<Layer>,
}

fn invalid(message: impl ToString) -> CommandError {
    CommandError::new(
        ErrorCode::ValidationError,
        format!("material.build: {}", message.to_string()),
    )
}

fn failed(message: impl ToString) -> CommandError {
    CommandError::new(
        ErrorCode::BlenderError,
        format!("material.build: {}", message.to_string()),
    )
}

impl Spec {
    fn parse(params: &Value) -> Result<Self, CommandError> {
        let mut p = params.clone();
        // The validator accepts integral JSON floats (including script numbers).
        for key in ["seed", "resolution"] {
            if let Some(v) = p.get_mut(key) {
                let n = v
                    .as_f64()
                    .filter(|n| (0.0..=u32::MAX as f64).contains(n) && n.fract() == 0.)
                    .ok_or_else(|| invalid(format!("expected an unsigned integer for {key}")))?;
                *v = json!(n as u32);
            }
        }
        let spec: Self = serde_json::from_value(p).map_err(invalid)?;
        if spec.name.trim().is_empty() || spec.name.contains('\0') {
            return Err(invalid("expected a nonempty material name"));
        }
        if let Some(preset) = &spec.preset
            && !ba_material_gpu::PRESETS.contains(&preset.as_str())
        {
            return Err(invalid(format!(
                "unknown preset '{preset}'; choose from {}",
                ba_material_gpu::PRESETS.join(", ")
            )));
        }
        if spec.scale.is_some_and(|s| !s.is_finite() || s <= 0.) {
            return Err(invalid("scale must be positive in meters per tile"));
        }
        if !(1..=4096).contains(&spec.size()) {
            return Err(invalid("resolution must be in 1..4096"));
        }
        let unit = |x: f32| (0.0..=1.0).contains(&x);
        let rgb = |color: Color| color.iter().all(|c| c.is_finite() && *c >= 0.);
        if ![spec.wear, spec.grime, spec.wetness, spec.dust]
            .into_iter()
            .chain(spec.roughness)
            .chain(spec.metallic)
            .all(unit)
            || !spec.color.into_iter().chain(spec.tint).all(rgb)
        {
            return Err(invalid(
                "use non-negative linear RGB and scalar controls in [0,1]",
            ));
        }
        for (i, layer) in spec.layers.iter().enumerate() {
            if !unit(layer.strength)
                || !layer.color.into_iter().all(rgb)
                || ![layer.roughness, layer.metallic, layer.coat]
                    .into_iter()
                    .flatten()
                    .all(unit)
            {
                return Err(invalid(format!(
                    "invalid color or strength/property outside [0,1] in layers[{i}]"
                )));
            }
            if layer.color.is_none()
                && layer.roughness.is_none()
                && layer.metallic.is_none()
                && layer.coat.is_none()
            {
                return Err(invalid(format!(
                    "layers[{i}] needs color, roughness, metallic or coat"
                )));
            }
        }
        Ok(spec)
    }

    fn size(&self) -> u32 {
        self.resolution.unwrap_or(1024)
    }
}

fn target(name: &str) -> Result<R, CommandError> {
    let ob = R::context()
        .and_then(|c| c.ptr("scene"))
        .and_then(|s| s.ptr("objects"))
        .and_then(|objects| objects.named(name))
        .map_err(failed)?
        .ok_or_else(|| {
            CommandError::new(ErrorCode::NotFound, format!("Object '{name}' not found"))
        })?;
    if ob.string("type").map_err(failed)? != "MESH" {
        return Err(invalid(format!("'{name}' is not a mesh")));
    }
    if ob.opt("library").map_err(failed)?.is_some()
        || ob
            .ptr("data")
            .and_then(|mesh| mesh.opt("library"))
            .map_err(failed)?
            .is_some()
    {
        return Err(invalid(format!(
            "'{name}' needs a local object and mesh for assignment"
        )));
    }
    Ok(ob)
}

pub fn handle(ctx: &mut CommandContext<'_>, params: &Value) -> Result<Value, CommandError> {
    let spec = Spec::parse(params)?;
    let _handles = Handles::acquire().map_err(failed)?;
    let object = spec.object.as_deref().map(target).transpose()?;
    let has_uv = object
        .map(|ob| ob.ptr("data")?.ptr("uv_layers")?.len())
        .transpose()
        .map_err(failed)?
        .is_some_and(|n| n > 0);
    let materials = R::data()
        .and_then(|data| data.ptr("materials"))
        .map_err(failed)?;
    let previous = materials.named(&spec.name).map_err(failed)?;
    if let Some(mat) = previous
        && mat.opt("library").map_err(failed)?.is_some()
    {
        return Err(invalid(format!("material '{}' is linked", spec.name)));
    }
    let maps = images::prepare(ctx, &spec, has_uv)?;
    let material = match previous {
        Some(mat) => mat,
        None => materials
            .make("new", &[Arg::Str(&spec.name)])
            .map_err(failed)?,
    };
    let mut created = Vec::new();
    let result = (|| -> Rna<Value> {
        if material.string("name")? != spec.name {
            return Err("Blender cannot use this exact material name".into());
        }
        let packed = images::pack(maps, &mut created)?;
        material.set_bool("use_nodes", true)?;
        let tree = material.ptr("node_tree")?;
        let old = images::owned(tree)?;
        let recipe = params.to_string();
        let repeat = blender_sys::rna::idprop_get(material.0, "ba_material_spec")
            .is_ok_and(|v| v.tag == blender_sys::rna::STRING && v.text() == recipe);
        graph::build(tree, &spec, &packed, repeat)?;
        if !repeat {
            material.custom("ba_material_spec", Arg::Str(&recipe))?;
        }
        if let Some(ob) = object {
            if ob.ptr("material_slots")?.len()? == 0 {
                ob.ptr("data")?
                    .ptr("materials")?
                    .exec("append", &[Arg::Ptr(material)])?;
            } else {
                ob.set_ptr("active_material", Some(material))?;
            }
        } else if previous.is_none() {
            material.set_bool("use_fake_user", true)?;
        }
        images::discard_unused(old);
        let names = packed
            .iter()
            .map(|(key, image)| Ok((key, image.string("name")?)))
            .collect::<Rna<BTreeMap<_, _>>>()?;
        Ok(json!({"name": spec.name, "images": names}))
    })();
    if result.is_err() {
        if previous.is_none() {
            let _ = materials.exec("remove", &[Arg::Ptr(material), Arg::Bool(true)]);
        }
        images::discard_unused(created);
    }
    result.map_err(failed)
}
