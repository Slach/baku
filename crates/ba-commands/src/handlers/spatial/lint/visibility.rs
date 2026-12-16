//! Cast from the camera's near plane to actual points on the defect.
//! The native query includes renderable instances and unselected occluders.
use super::super::{Camera, gather_err, parse_shim, transform_point};
use super::{CommandError, Hit, json};
use blender_sys::BlenderEngine;
use glam::DVec3;

pub(super) fn check(
    engine: &BlenderEngine,
    cam: &Camera,
    hits: &mut [Hit],
) -> Result<(), CommandError> {
    let forward = DVec3::from(cam.forward());
    let eye = DVec3::from(cam.location());
    let mut rays = vec![];
    let mut tests = vec![];
    for (i, hit) in hits.iter_mut().enumerate() {
        if hit.key.kind == "uv_missing" {
            continue;
        } // No local defect.
        hit.details["visible"] = json!(false);
        for &p in &hit.probes {
            let [x, y, z] = transform_point(&cam.view, p.to_array());
            let depth = -z;
            if !(cam.clip_start..=cam.clip_end).contains(&depth) {
                continue;
            }
            let (u, v) = if cam.perspective() {
                cam.to_frame(x / depth, y / depth)
            } else {
                cam.to_frame(x, y)
            };
            if !(0.0..=1.).contains(&u) || !(0.0..=1.).contains(&v) {
                continue;
            }
            let dir = if cam.perspective() {
                (p - eye) / depth
            } else {
                forward
            };
            let distance = depth - cam.clip_start;
            let o = p - dir * distance;
            rays.push([o.x, o.y, o.z, dir.x, dir.y, dir.z]);
            tests.push((i, distance));
        }
    }
    if rays.is_empty() {
        return Ok(());
    }
    let raw = engine
        .inspect_op_json("spatial_raycast", &json!({"rays":rays}).to_string())
        .map_err(gather_err)?;
    let result = parse_shim(&raw, "spatial_raycast")?;
    for ((i, distance), sample) in tests
        .into_iter()
        .zip(result["hits"].as_array().into_iter().flatten())
    {
        // A nearer face of the very same object is also an occluder.
        let tolerance = 16. * f64::from(f32::EPSILON) * distance.max(1.);
        if sample["distance"]
            .as_f64()
            .is_some_and(|d| (d - distance).abs() <= tolerance)
            && hits[i]
                .key
                .objects
                .iter()
                .any(|name| sample["object"] == *name)
        {
            hits[i].details["visible"] = json!(true);
        }
    }
    Ok(())
}
