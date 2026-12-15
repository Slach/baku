//! Shared scene health facts behind `scene.validate` and `script.run`'s problems block.
//!
//! One shim call (`ba_inspect_op_json("health_facts")`) gathers invalid drivers on any
//! datablock, depsgraph dependency cycles, zero-scale objects, missing image files,
//! render-visible geometry without a material and datablock counts. Shaping and capping is
//! Rust.

use ba_protocol::{CommandError, ErrorCode};
use blender_sys::BlenderEngine;
use serde_json::{Value, json};

use super::asset::rna::R;
use super::scene::shim_err;

/// Items listed per health category; `total` always counts all of them.
#[allow(dead_code)]
pub(crate) const HEALTH_LIST_CAP: u64 = 10;

/// Raw health facts from the shim. `limit` caps each list (0 = everything); totals are exact.
/// Evaluates the depsgraph first so driver validity flags and cycle detection are current.
pub(crate) fn health_facts(engine: &BlenderEngine, limit: u64) -> Result<Value, CommandError> {
    engine.depsgraph_update().map_err(shim_err)?;
    let raw = engine
        .inspect_op_json("health_facts", &json!({"limit": limit}).to_string())
        .map_err(shim_err)?;
    serde_json::from_str(&raw).map_err(|e| {
        CommandError::new(
            ErrorCode::InternalError,
            format!("Invalid health_facts JSON: {e}"),
        )
    })
}

/// Only a live F-curve (or driver) on the object's own scale can explain a zero.
fn scale_axis(curve: R) -> Option<usize> {
    if curve.string("data_path").ok()? != "scale"
        || curve.boolean("mute").ok()?
        || !curve.boolean("is_valid").ok()?
    {
        return None;
    }
    if let Some(group) = curve.opt("group").ok()?
        && group.boolean("mute").ok()?
    {
        return None;
    }
    match curve.opt("driver").ok()? {
        Some(driver) if !driver.boolean("is_valid").ok()? => return None,
        None if curve.boolean("is_empty").ok()? => return None,
        _ => {}
    }
    match curve.int("array_index").ok()? {
        index @ 0..=2 => Some(index as usize),
        _ => None,
    }
}

/// Read only animation channels, without evaluating another frame or inspecting geometry.
fn animated_scale(object: R) -> [bool; 3] {
    let mut animated = [false; 3];
    let Ok(Some(data)) = object.opt("animation_data") else {
        return animated;
    };
    let children = |parent: R, key: &str| parent.ptr(key).and_then(R::items).unwrap_or_default();
    let mut mark = |curves: Vec<R>| {
        for axis in curves.into_iter().filter_map(scale_axis) {
            animated[axis] = true;
        }
    };
    mark(children(data, "drivers"));
    if let (Ok(Some(action)), Ok(slot)) = (data.opt("action"), data.int("action_slot_handle")) {
        let bags = children(action, "layers")
            .into_iter()
            .filter(|layer| layer.num("influence") != Ok(0.0))
            .flat_map(|layer| children(layer, "strips"))
            .flat_map(|strip| children(strip, "channelbags"));
        for bag in bags {
            if bag.int("slot_handle") == Ok(slot) {
                mark(children(bag, "fcurves"));
            }
        }
    }
    animated
}

// Same cutoff as the shim's add_zero_scale.
const ZERO_SCALE: f32 = 1e-8;

fn static_axes(scale: [f32; 3], object: Option<R>) -> Vec<&'static str> {
    let animated = object.map(animated_scale).unwrap_or_default();
    ["X", "Y", "Z"]
        .into_iter()
        .enumerate()
        .filter_map(|(i, axis)| (scale[i].abs() <= ZERO_SCALE && !animated[i]).then_some(axis))
        .collect()
}

/// The shim reports zeroes at the current frame, including e.g. sparks keyed from 0 to 1.
/// Keep the raw finding if RNA is unavailable. The caller holds the RNA handle table.
pub(super) fn static_zero_scales(health: &Value) -> Vec<(String, Vec<&'static str>)> {
    let mut result = Vec::new();
    let Some(items) = health["zero_scale"]
        .as_array()
        .filter(|items| !items.is_empty())
    else {
        return result;
    };
    let objects = R::data().and_then(|data| data.ptr("objects")).ok();
    for item in items {
        let Some(name) = item["object"].as_str() else {
            continue;
        };
        let scale = std::array::from_fn(|i| item["scale"][i].as_f64().unwrap_or(1.0) as f32);
        let object = objects.and_then(|objects| objects.named(name).ok().flatten());
        let axes = static_axes(scale, object);
        if !axes.is_empty() {
            result.push((name.to_owned(), axes));
        }
    }

    // A capped script digest can be full of pop-ins. Only when filtering freed space
    // and the shim omitted candidates, read the remaining scales in bulk in Main order.
    if result.len() < items.len()
        && health["zero_scale_total"].as_u64().unwrap_or(0) > items.len() as u64
        && let Some(objects) = objects
        && let (Ok(scales), Ok(objects)) = (objects.floats("scale", 3), objects.items())
    {
        for (scale, object) in scales
            .as_chunks::<3>()
            .0
            .iter()
            .zip(objects)
            .filter(|(scale, _)| scale.iter().any(|v| v.abs() <= ZERO_SCALE))
            .skip(items.len())
        {
            let axes = static_axes(*scale, Some(object));
            if !axes.is_empty()
                && let Ok(name) = object.string("name")
            {
                result.push((name, axes));
                if result.len() == items.len() {
                    break;
                }
            }
        }
    }
    result
}
