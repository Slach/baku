//! Compare materials in the warm renderer without editing links, slots or IDs.
//! Resolve every socket on the original graph before rendering the first tile.
use super::invalid;
use crate::handlers::asset::{
    Handles,
    rna::{Arg, R},
    shader,
};
use ba_protocol::{CommandError, ErrorCode};
use blender_sys::BlenderEngine;
use serde_json::{Value, json};

#[cfg(test)]
mod tests;

pub(super) struct Sheet {
    tiles: Vec<Vec<Edit>>,
    _handles: Handles,
}

impl Sheet {
    pub(super) fn prepare(params: &Value) -> Result<Option<Self>, CommandError> {
        let Some(rows) = params.get("variants") else {
            return Ok(None);
        };
        let rows = rows
            .as_array()
            .filter(|v| (1..=9).contains(&v.len()))
            .ok_or_else(|| {
                invalid(
                    "Expected 1..9 material variants",
                    "Pass one {label, material, overrides} per tile.",
                )
            })?;
        for key in [
            "images",
            "views",
            "targets",
            "shots",
            "per_shot",
            "frames",
            "count",
            "frame_start",
            "frame_end",
            "labels",
            "labels_from_markers",
        ] {
            if params.get(key).is_some() {
                return Err(invalid(
                    format!("variants cannot be combined with {key}"),
                    "Variants supply their own labels and all use the current frame.",
                ));
            }
        }
        let handles = Handles::acquire().map_err(failed)?;
        let materials = R::data().and_then(|d| d.ptr("materials")).map_err(failed)?;
        let mut tiles = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            tiles.push(prepare_tile(materials, row).map_err(|e| {
                invalid(
                    format!("variants[{i}]: {e}"),
                    "Use a local, unanimated material.build shader or unlinked Principled inputs.",
                )
            })?);
        }
        Ok(Some(Self {
            tiles,
            _handles: handles,
        }))
    }

    pub(super) fn render(
        &self,
        eng: &BlenderEngine,
        mut render_tile: impl FnMut(usize) -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        let mut changed = false;
        let result = self
            .tiles
            .iter()
            .enumerate()
            .try_for_each(|(index, edits)| {
                changed |= !edits.is_empty();
                let mut guard = Guard::apply(edits)?;
                render_tile(index)?;
                guard.restore()
            });
        // Each render evaluates its own inputs, but RNA sync alone leaves the
        // viewport graph on the last variant. All guards (even on partial
        // apply or render failure) have restored the originals at this point.
        if changed {
            eng.depsgraph_update().map_err(super::map_err)?;
        }
        result
    }
}

fn failed(reason: String) -> CommandError {
    CommandError::new(
        ErrorCode::BlenderError,
        format!("Material variant: {reason}"),
    )
}

fn prepare_tile(materials: R, row: &Value) -> Result<Vec<Edit>, String> {
    let name = row["material"].as_str().ok_or("missing material")?;
    let mat = materials
        .named(name)?
        .ok_or_else(|| format!("no material '{name}'"))?;
    if mat.opt("library")?.is_some() {
        return Err(format!("material '{name}' is linked"));
    }
    let tree = mat.ptr("node_tree")?;
    if tree.opt("animation_data")?.is_some() {
        return Err(format!("material '{name}' has shader animation or drivers"));
    }
    let nodes = tree.ptr("nodes")?;
    let overrides = row["overrides"]
        .as_object()
        .ok_or("expected an overrides object")?;
    // Finish presets change only controls; explicit values take precedence.
    let mut controls = match overrides.get("preset").map(Value::as_str) {
        None => json!({}),
        Some(Some("matte")) => json!({"roughness":0.9,"metallic":0}),
        Some(Some("satin")) => json!({"roughness":0.4,"metallic":0}),
        Some(Some("glossy")) => json!({"roughness":0.1,"metallic":0}),
        Some(Some("metal")) => json!({"roughness":0.25,"metallic":1}),
        Some(Some("wet")) => json!({"wetness":1}),
        Some(Some("worn")) => json!({"wear":0.8}),
        Some(Some("dirty")) => json!({"grime":0.8}),
        Some(Some("dusty")) => json!({"dust":0.8}),
        _ => return Err("unknown finish preset".into()),
    };
    for (key, value) in overrides {
        if key != "preset" {
            controls[key] = value.clone();
        }
    }
    let mut edits = Vec::new();
    for (key, value) in controls.as_object().unwrap() {
        let control = match key.as_str() {
            "roughness" => "BA Roughness",
            "metallic" => "BA Metallic",
            "scale" => "BA Scale",
            "color" => "BA Color",
            "tint" => "BA Tint",
            "wear" => "BA Wear",
            "grime" => "BA Grime",
            "wetness" => "BA Wetness",
            "dust" => "BA Dust",
            _ => return Err(format!("unsupported control '{key}'")),
        };
        let socket = if let Some(node) = nodes.named(control)? {
            let kind = if matches!(key.as_str(), "color" | "tint") {
                "ShaderNodeRGB"
            } else {
                "ShaderNodeValue"
            };
            if shader::node_kind(node) != kind {
                return Err(format!("'{name}' needs a {kind} node for {control}"));
            }
            node.ptr("outputs")?.at(0)?
        } else {
            let input = match key.as_str() {
                "roughness" => "Roughness",
                "metallic" => "Metallic",
                "color" | "tint" => "Base Color",
                _ => return Err(format!("'{name}' has no {control} node")),
            };
            if key == "tint" && controls.get("color").is_some() {
                return Err("separate color and tint require a BA Tint node".into());
            }
            nodes
                .named("Principled BSDF")?
                .and_then(|node| shader::input(node, input))
                .filter(|s| !shader::is_linked(*s))
                .ok_or_else(|| format!("'{name}' needs {control} or an unlinked {input} input"))?
        };
        let (before, after) = if matches!(key.as_str(), "tint" | "color") {
            let old = socket.array("default_value")?;
            if old.len() != 4 {
                return Err(format!("expected an RGBA socket for {key}"));
            }
            let mut rgba: Vec<f32> = serde_json::from_value(value.clone())
                .map_err(|_| format!("expected linear RGB or RGBA for {key}"))?;
            if rgba.len() == 3 {
                rgba.push(old[3]);
            }
            if rgba.len() != 4 || !rgba.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(format!("expected linear RGB or RGBA in 0..1 for {key}"));
            }
            (Setting::Color(old), Setting::Color(rgba))
        } else {
            let n = value
                .as_f64()
                .ok_or_else(|| format!("{key} must be numeric"))? as f32;
            if !n.is_finite()
                || if key == "scale" {
                    n <= 0.
                } else {
                    !(0.0..=1.0).contains(&n)
                }
            {
                return Err(format!("invalid {key} value"));
            }
            (
                Setting::Scalar(socket.num("default_value")?),
                Setting::Scalar(n),
            )
        };
        edits.push(Edit {
            socket,
            before,
            after,
        });
    }
    Ok(edits)
}

enum Setting {
    Scalar(f32),
    Color(Vec<f32>),
}

impl Setting {
    fn write(&self, socket: R) -> Result<(), String> {
        let arg = match self {
            Self::Scalar(v) => Arg::Num(f64::from(*v)),
            Self::Color(v) => Arg::Array(v),
        };
        socket.write("default_value", arg)
    }
}

struct Edit {
    socket: R,
    before: Setting,
    after: Setting,
}

struct Guard<'a> {
    edits: &'a [Edit],
}

impl<'a> Guard<'a> {
    fn apply(edits: &'a [Edit]) -> Result<Self, CommandError> {
        let mut guard = Guard { edits: &[] };
        for (i, edit) in edits.iter().enumerate() {
            // Include this socket even if RNA signals an error after writing.
            guard.edits = &edits[..=i];
            edit.after.write(edit.socket).map_err(failed)?;
        }
        if !edits.is_empty() {
            blender_sys::rna::sync(false);
        }
        Ok(guard)
    }

    // A successful render must not proceed to the next tile or publish the
    // sheet if restoration failed. Attempt every write even after an error.
    fn restore(&mut self) -> Result<(), CommandError> {
        if self.edits.is_empty() {
            return Ok(());
        }
        let mut result = Ok(());
        for edit in std::mem::take(&mut self.edits).iter().rev() {
            if let Err(e) = edit.before.write(edit.socket) {
                result = Err(failed(format!("restoring socket: {e}")));
            }
        }
        blender_sys::rna::sync(true);
        result
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.restore() {
            eprintln!("[baku] {e:?}");
        }
    }
}
