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
    pigment: Option<Color>,
    #[serde(default)]
    jointless: bool,
    #[serde(default)]
    rotation: f32,
    #[serde(default)]
    coat: f32,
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

fn at_row(batch: bool, index: usize, mut error: CommandError) -> CommandError {
    let path = if batch {
        format!("params.materials[{index}]")
    } else {
        "params".into()
    };
    error.message = format!("{path}: {}", error.message);
    error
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
        // Blender 5.3 truncates ID names to 255 UTF-8 bytes. Reject truncation
        // before staging even the first graph: adding and removing temporary
        // nodes can advance the tree's serialized node identifiers.
        if spec.name.trim().is_empty() || spec.name.contains('\0') || spec.name.len() > 255 {
            return Err(invalid(
                "expected a nonempty material name of at most 255 UTF-8 bytes",
            ));
        }
        if let Some(preset) = &spec.preset
            && !ba_material_gpu::PRESETS.contains(&preset.as_str())
        {
            return Err(invalid(format!(
                "unknown preset '{preset}'; choose from {}",
                ba_material_gpu::PRESETS.join(", ")
            )));
        }
        if spec.rotation != 0. && (spec.preset.is_none() || spec.rotation % 90. != 0.) {
            return Err(invalid(
                "rotation requires a preset and a multiple of 90 degrees",
            ));
        }
        if spec.jointless && !matches!(spec.preset.as_deref(), Some("brick" | "ceramic")) {
            return Err(invalid("jointless requires brick or ceramic")
                .with_details(json!({"param":"jointless","allowed_presets":["brick","ceramic"]})));
        }
        if spec.scale.is_some_and(|s| !s.is_finite() || s <= 0.) {
            return Err(invalid("scale must be positive in meters per tile"));
        }
        if !(1..=4096).contains(&spec.size()) {
            return Err(invalid("resolution must be in 1..4096"));
        }
        let unit = |x: f32| (0.0..=1.0).contains(&x);
        let rgb = |color: Color| color.iter().all(|c| c.is_finite() && *c >= 0.);
        for (key, value) in [
            ("wear", Some(spec.wear)),
            ("grime", Some(spec.grime)),
            ("wetness", Some(spec.wetness)),
            ("dust", Some(spec.dust)),
            ("coat", Some(spec.coat)),
            ("roughness", spec.roughness),
            ("metallic", spec.metallic),
        ] {
            if value.is_some_and(|v| !unit(v)) {
                return Err(invalid(format!("{key} must be in [0,1]")));
            }
        }
        for (key, color) in [
            ("color", spec.color),
            ("tint", spec.tint),
            ("pigment", spec.pigment),
        ] {
            if color.is_some_and(|c| !rgb(c)) {
                return Err(invalid(format!("{key} requires non-negative linear RGB")));
            }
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
        self.resolution.unwrap_or(2048)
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

/// Offer a batch only for used, local, simple surfaces. A bounded scan keeps
/// this optional hint cheap on library-heavy files; never fail an open for it.
pub(super) fn suggest(out: &mut Value) {
    fn flat() -> Rna<Vec<String>> {
        let _handles = Handles::acquire()?;
        let materials = R::data()?.ptr("materials")?;
        let mut names = Vec::new();
        for i in 0..materials.len()?.min(96) {
            let mat = materials.at(i)?;
            if mat.int("users")? == 0
                || mat.opt("library")?.is_some()
                || mat.boolean("is_grease_pencil") == Ok(true)
            {
                continue;
            }
            if let Some(tree) = mat.opt("node_tree")? {
                let nodes = tree.ptr("nodes")?;
                if nodes.len()? > 2
                    || !nodes
                        .items()?
                        .iter()
                        .any(|n| n.string("bl_idname").as_deref() == Ok("ShaderNodeBsdfPrincipled"))
                {
                    continue;
                }
            }
            names.push(mat.string("name")?);
            if names.len() == 32 {
                break;
            }
        }
        Ok(names)
    }
    if let Ok(names) = flat()
        && !names.is_empty()
    {
        out["flat_materials"] = json!(names);
        out["next_step"] = json!(
            "For textures, replace flat_materials by name in one script: await ba.material.build({materials:[{name:'Panel',preset:'wood',scale:1.4}],lint:true}); compare render.contact_sheet({variants:[...]}). See ba describe material.build."
        );
    }
}

struct Target {
    object: Option<R>,
    previous: Option<R>,
    has_uv: bool,
}

fn resolve(materials: R, spec: &Spec) -> Result<Target, CommandError> {
    let object = spec.object.as_deref().map(target).transpose()?;
    let has_uv = object
        .map(|ob| ob.ptr("data")?.ptr("uv_layers")?.len())
        .transpose()
        .map_err(failed)?
        .is_some_and(|n| n > 0);
    let previous = materials.named(&spec.name).map_err(failed)?;
    if let Some(mat) = previous
        && mat.boolean("is_grease_pencil") == Ok(true)
    {
        return Err(invalid(
            "Grease Pencil materials do not use a Principled surface",
        ));
    }
    if let Some(mat) = previous
        && mat.opt("library").map_err(failed)?.is_some()
    {
        return Err(invalid(format!("material '{}' is linked", spec.name)));
    }
    Ok(Target {
        object,
        previous,
        has_uv,
    })
}

#[derive(Default)]
struct Batch {
    indexed: bool,
    enabled: Vec<R>,
    created: Vec<R>,
    added: Vec<R>,
    staged: Vec<graph::Edit>,
    retired: BTreeMap<u64, R>,
    slots: Vec<(R, bool, Option<R>)>,
}

impl Batch {
    fn rollback(self, materials: R) {
        for (object, empty, old) in self.slots.into_iter().rev() {
            if empty {
                let _ = object
                    .ptr("data")
                    .and_then(|d| d.ptr("materials"))
                    .and_then(|slots| slots.invoke("clear"));
            } else {
                let _ = object.set_ptr("active_material", old);
            }
        }
        for edit in self.staged {
            edit.cancel();
        }
        for mat in self.enabled {
            let _ = mat.set_bool("use_nodes", false);
        }
        for mat in self.added {
            let _ = materials.exec("remove", &[Arg::Ptr(mat), Arg::Bool(true)]);
        }
        images::discard_unused(self.created);
    }

    fn prepare(
        &mut self,
        ctx: &CommandContext<'_>,
        materials: R,
        specs: &[Spec],
        targets: &[Target],
    ) -> Result<Vec<Value>, CommandError> {
        let mut packed = Vec::new();
        // Bake each distinct recipe only once. Never pass RNA handles to workers.
        let mut cache = BTreeMap::new();
        type Key<'a> = (&'a str, u32, u32, bool, u32);
        let key = |i: usize| -> Option<Key<'_>> {
            let spec = &specs[i];
            Some((
                spec.preset.as_deref()?,
                spec.size(),
                spec.seed,
                spec.jointless,
                (spec.rotation / 90.).rem_euclid(4.) as u32,
            ))
        };
        for start in (0..specs.len()).step_by(2) {
            let range = start..(start + 2).min(specs.len());
            let mut jobs = Vec::new();
            for k in range.clone().filter_map(key) {
                if !cache.contains_key(&k) && !jobs.contains(&k) {
                    jobs.push(k);
                }
            }
            if !jobs.is_empty() {
                let recipes: Vec<_> = jobs
                    .iter()
                    .map(|&(preset, size, seed, jointless, quarter_turns)| {
                        ba_material_gpu::Recipe {
                            preset,
                            size,
                            seed,
                            jointless,
                            quarter_turns,
                        }
                    })
                    .collect();
                let maps = ba_material_gpu::generate_group(&recipes)
                    .map_err(|e| failed(format!("GPU presets: {e:#}")))?;
                for (k, (maps, _)) in jobs.into_iter().zip(maps) {
                    let images =
                        images::pack(images::generated(maps), &mut self.created).map_err(failed)?;
                    cache.insert(k, images);
                }
            }
            for i in range {
                let maps = images::prepare(ctx, &specs[i], targets[i].has_uv)
                    .map_err(|e| at_row(self.indexed, i, e))?;
                let mut inputs = key(i).map(|k| cache[&k].clone()).unwrap_or_default();
                inputs.extend(
                    images::pack(maps, &mut self.created)
                        .map_err(|e| at_row(self.indexed, i, failed(e)))?,
                );
                packed.push(inputs);
            }
        }
        self.stage(materials, specs, targets, packed)
            .map_err(failed)
    }

    fn stage(
        &mut self,
        materials: R,
        specs: &[Spec],
        targets: &[Target],
        packed: Vec<BTreeMap<String, R>>,
    ) -> Rna<Vec<Value>> {
        let mut results = Vec::new();
        let mut bindings = Vec::new();
        for ((spec, target), maps) in specs.iter().zip(targets).zip(packed) {
            let mat = match target.previous {
                Some(mat) => mat,
                None => {
                    let mat = materials.make("new", &[Arg::Str(&spec.name)])?;
                    self.added.push(mat);
                    if mat.string("name")? != spec.name {
                        return Err("Blender cannot use this exact material name".into());
                    }
                    if target.object.is_none() {
                        mat.set_bool("use_fake_user", true)?;
                    }
                    mat
                }
            };
            if !mat.boolean("use_nodes")? {
                mat.set_bool("use_nodes", true)?;
                if target.previous.is_some() {
                    self.enabled.push(mat);
                }
            }
            let tree = mat.ptr("node_tree")?;
            for image in images::owned(tree)? {
                self.retired.insert(image.0.to_bits(), image);
            }
            if let Some(edit) = graph::stage(tree, spec, &maps, target.previous.is_some())? {
                self.staged.push(edit);
            }
            if let Some(ob) = target.object {
                bindings.push((ob, mat));
            }
            let names = maps
                .iter()
                .map(|(key, image)| Ok((key, image.string("name")?)))
                .collect::<Rna<BTreeMap<_, _>>>()?;
            results.push(json!({"name":spec.name,"images":names}));
        }
        for (ob, mat) in bindings {
            let empty = ob.ptr("material_slots")?.len()? == 0;
            let old = ob.opt("active_material")?;
            if empty {
                ob.ptr("data")?
                    .ptr("materials")?
                    .exec("append", &[Arg::Ptr(mat)])?;
            } else {
                ob.set_ptr("active_material", Some(mat))?;
            }
            self.slots.push((ob, empty, old));
            if ob.opt("active_material")?.map(|m| m.0) != Some(mat.0) {
                return Err("material assignment did not stick".into());
            }
        }
        Ok(results)
    }
}

pub fn handle(ctx: &mut CommandContext<'_>, params: &Value) -> Result<Value, CommandError> {
    let batch = params.get("materials").is_some();
    let specs = if batch {
        if params
            .as_object()
            .unwrap()
            .keys()
            .any(|k| !matches!(k.as_str(), "materials" | "lint"))
        {
            return Err(invalid("put finish properties inside each materials entry"));
        }
        let rows = params["materials"]
            .as_array()
            .filter(|v| (1..=32).contains(&v.len()))
            .ok_or_else(|| invalid("expected 1–32 materials"))?;
        rows.iter()
            .enumerate()
            .map(|(i, row)| Spec::parse(row).map_err(|e| at_row(true, i, e)))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![Spec::parse(params).map_err(|e| at_row(false, 0, e))?]
    };
    let _handles = Handles::acquire().map_err(failed)?;
    let materials = R::data().and_then(|d| d.ptr("materials")).map_err(failed)?;
    let mut names = std::collections::HashSet::new();
    let mut slots = std::collections::HashSet::new();
    let mut targets = Vec::new();
    for (i, spec) in specs.iter().enumerate() {
        if !names.insert(&spec.name) {
            return Err(at_row(
                batch,
                i,
                invalid(format!("duplicate material '{}'", spec.name)),
            ));
        }
        let t = resolve(materials, spec).map_err(|e| at_row(batch, i, e))?;
        if let Some(ob) = t.object {
            let data = ob.ptr("data").map_err(failed)?;
            let slot = ob.int("active_material_index").map_err(failed)?;
            if !slots.insert((data.0.to_bits(), slot)) {
                return Err(at_row(
                    batch,
                    i,
                    invalid("two entries target the same mesh slot"),
                ));
            }
        }
        targets.push(t);
    }
    let mut txn = Batch {
        indexed: batch,
        ..Default::default()
    };
    let mut results = match txn.prepare(ctx, materials, &specs, &targets) {
        Ok(rows) => rows,
        Err(e) => {
            txn.rollback(materials);
            return Err(e);
        }
    };
    for edit in txn.staged {
        edit.commit().map_err(failed)?;
    }
    images::discard_unused(txn.retired.into_values().chain(txn.created).collect());
    crate::eval::mark(ctx.state, crate::eval::Pending::Tagged);
    if !batch {
        return Ok(results.remove(0));
    }
    let mut out = json!({"materials":results});
    if params["lint"] == true {
        out["lint"] =
            super::spatial::material_lint(ctx).unwrap_or_else(|e| json!({"error":e.message}));
    }
    Ok(out)
}
