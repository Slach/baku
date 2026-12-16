//! Cast from the camera's near plane to actual points on the defect.
//! The native query includes renderable instances and unselected occluders.
use super::super::{Camera, gather_err, transform_point};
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
    #[derive(serde::Serialize)]
    struct Request {
        rays: Vec<[f64; 6]>,
    }
    #[derive(serde::Deserialize)]
    struct Sample {
        object: String,
        distance: Option<f64>,
    }
    #[derive(serde::Deserialize)]
    struct Response {
        hits: Vec<Option<Sample>>,
    }

    let request = serde_json::to_string(&Request { rays }).unwrap();
    let raw = engine
        .inspect_op_json("spatial_raycast", &request)
        .map_err(gather_err)?;
    let response: Response = serde_json::from_str(&raw).map_err(|e| {
        CommandError::new(
            ba_protocol::ErrorCode::InternalError,
            format!("Invalid spatial_raycast JSON: {e}"),
        )
    })?;
    for ((i, distance), sample) in tests.into_iter().zip(response.hits) {
        let Some(sample) = sample else { continue };
        // A nearer face of the very same object is also an occluder.
        let tolerance = 16. * f64::from(f32::EPSILON) * distance.max(1.);
        if sample
            .distance
            .is_some_and(|d| (d - distance).abs() <= tolerance)
            && hits[i].key.objects.contains(&sample.object)
        {
            hits[i].details["visible"] = json!(true);
        }
    }
    Ok(())
}
