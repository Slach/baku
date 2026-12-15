//! Opt-in scene diagnostics. Renderers never call lint; escalation runs after
//! measurement, policy, baseline comparison and top-N selection.
mod geometry;
mod mesh;
mod output;
mod uv;

use super::{
    Frame, Hierarchy, MAX_FRAMES, box_corners, box_edges, exact_pairs, gather_frames, occlusion,
    pixels, project_points, validation,
};
use crate::CommandContext;
use ba_protocol::{CommandError, ErrorCode};
use geometry::Bounds;
use mesh::Mesh;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

fn frames(params: &Value) -> Result<Option<Vec<i64>>, CommandError> {
    let bad = || {
        validation(
            "Use --frames START:END [--step N], one frame or a JSON frame array (-1048574..1048574; max 10000 samples)",
        )
    };
    let check = |n: i64| {
        if (-1048574..=1048574).contains(&n) {
            Ok(n)
        } else {
            Err(bad())
        }
    };
    let step = params["step"].as_i64().unwrap_or(1);
    if let Some((a, b)) = params["frames"].as_str().and_then(|s| s.split_once(':')) {
        let a = check(a.parse().map_err(|_| bad())?)?;
        let b = check(b.parse().map_err(|_| bad())?)?;
        if step < 1 || b < a || (b - a) / step >= MAX_FRAMES as i64 {
            return Err(bad());
        }
        return Ok(Some((a..=b).step_by(step as usize).collect()));
    }
    if params.get("step").is_some() {
        return Err(bad());
    }
    let mut list = match &params["frames"] {
        Value::Null => return Ok(None),
        Value::Array(arr) => arr
            .iter()
            .map(|v| check(v.as_i64().ok_or_else(bad)?))
            .collect::<Result<Vec<_>, _>>()?,
        v => vec![check(v.as_i64().ok_or_else(bad)?)?],
    };
    if list.is_empty() || list.len() > MAX_FRAMES {
        return Err(bad());
    }
    list.sort_unstable();
    list.dedup();
    Ok(Some(list))
}

#[derive(Serialize, Deserialize, Hash, Eq, PartialEq, Clone)]
struct Key {
    frame: i64,
    objects: Vec<String>,
    kind: String,
    triangle: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    entries: Vec<(Key, f64)>,
}

struct Hit {
    key: Key,
    value: f64,
    error: bool,
    bounds: Bounds,
    details: Value,
}

#[derive(Default)]
struct Track {
    // Keep the actual contact history separate from the regressed frames.
    contact_frames: usize,
    last_contact: Option<i64>,
    first_contact: Option<i64>,
    frames: Vec<i64>,
    peak: Option<Hit>,
    count: usize,
    visible: bool,
    changed: bool,
    first: Option<f64>,
}

#[derive(Default)]
struct Scan {
    old: Option<HashMap<Key, f64>>,
    save: Option<Vec<(Key, f64)>>,
    tracks: BTreeMap<(Vec<String>, String), Track>,
    signatures: HashMap<String, blake3::Hash>,
    moving: HashSet<String>,
    allowed: HashSet<(String, String)>,
    include_static: bool,
    samples: Vec<i64>,
}

impl Scan {
    fn observe(&mut self, mut hit: Hit, frame: &Frame, size: [i64; 2], visible: &HashSet<&str>) {
        let key = &hit.key;
        if let Some(save) = &mut self.save {
            save.push((key.clone(), hit.value));
        }
        let track = self
            .tracks
            .entry((key.objects.clone(), key.kind.clone()))
            .or_default();
        if track.last_contact != Some(key.frame) {
            track.first_contact.get_or_insert(key.frame);
            track.last_contact = Some(key.frame);
            track.contact_frames += 1;
        }
        if (hit.value - *track.first.get_or_insert(hit.value)).abs() > 1e-5 {
            track.changed = true;
        }
        if let Some(old) = &self.old {
            if let Some(&before) = old.get(key) {
                if hit.value <= before + 1e-5 {
                    return;
                }
                hit.details["previous_value"] = json!(before);
                hit.details["change"] = json!("increased");
            } else {
                hit.details["change"] = json!("new");
            }
        }
        if track.frames.last() != Some(&key.frame) {
            track.frames.push(key.frame);
        }
        track.count += 1;
        // Avoid projecting every affected triangle of a dense UV island.
        if key.triangle.is_some()
            && track
                .peak
                .as_ref()
                .is_some_and(|p| p.value >= hit.value && p.details["visible"] != false)
        {
            return;
        }
        if let Some(cam) = frame
            .camera
            .as_ref()
            .filter(|c| matches!(c.kind.as_str(), "PERSP" | "ORTHO"))
        {
            let Bounds(lo, hi) = hit.bounds;
            let p = project_points(
                cam,
                &box_corners(lo.to_array(), hi.to_array()),
                &box_edges(),
            );
            let shown = p.visible_fraction() > 0.
                && key.objects.iter().any(|n| visible.contains(n.as_str()));
            hit.details["visible"] = json!(shown);
            hit.details["camera"] = json!(frame.camera_name);
            hit.details["resolution"] = json!(size);
            hit.details["bbox_px"] = p
                .bounds
                .map(|b| pixels(b, size[0], size[1]))
                .unwrap_or(Value::Null);
            track.visible |= shown;
        } else {
            track.visible = true;
        }
        if track.peak.as_ref().is_none_or(|old| {
            hit.value > old.value
                || (hit.value == old.value
                    && hit.details["visible"] == true
                    && old.details["visible"] != true)
        }) {
            track.peak = Some(hit);
        }
    }

    fn frame(
        &mut self,
        ctx: &CommandContext<'_>,
        params: &Value,
        hierarchy: &Hierarchy,
        frame: &Frame,
        size: [i64; 2],
    ) -> Result<(), CommandError> {
        let (meshes, mm) = mesh::read(frame).map_err(|e| {
            CommandError::new(
                ErrorCode::BlenderError,
                format!("Lint frame {}: {e}", frame.frame),
            )
        })?;
        let mut hits = vec![];
        let mut targets = vec![];
        for m in &meshes {
            let first = self.signatures.entry(m.name.clone()).or_insert(m.signature);
            if (self.samples.len() == 1 && m.animated) || *first != m.signature {
                self.moving.insert(m.name.clone());
            }
            if m.missing || !m.issues.is_empty() {
                targets.push(vec![m.name.clone()]);
            }
        }
        let mut candidates = vec![];
        for (i, a) in meshes.iter().enumerate() {
            for b in &meshes[i + 1..] {
                if !a.bounds.overlaps(b.bounds)
                    || self.allowed.contains(&(a.name.clone(), b.name.clone()))
                {
                    continue;
                }
                if !self.include_static
                    && (hierarchy.chain(&a.name).contains(&b.name.as_str())
                        || hierarchy.chain(&b.name).contains(&a.name.as_str()))
                {
                    continue;
                }
                if !self.include_static
                    && self.old.is_none()
                    && self.save.is_none()
                    && self.samples.len() == 1
                    && !a.animated
                    && !b.animated
                {
                    continue;
                }
                candidates.push((a, b));
            }
        }
        if !candidates.is_empty() {
            let pairs = candidates
                .iter()
                .map(|(a, b)| json!([a.name, b.name]))
                .collect();
            let exact = exact_pairs(ctx.engine, pairs, Some(frame.frame))?;
            for ((a, b), row) in candidates.into_iter().zip(exact) {
                if let Some(hit) = pair(a, b, frame.frame, mm, &row) {
                    hits.push(hit);
                }
            }
        }
        if hits.is_empty() && targets.is_empty() {
            return Ok(());
        }
        let mut visible = HashSet::new();
        if frame
            .camera
            .as_ref()
            .is_some_and(|c| matches!(c.kind.as_str(), "PERSP" | "ORTHO"))
        {
            targets.extend(
                hits.iter()
                    .flat_map(|h| h.key.objects.iter().map(|name| vec![name.clone()])),
            );
            targets.sort_unstable();
            targets.dedup();
            let occ = occlusion(ctx.engine, params, &targets, &[frame.frame])?;
            let rows = occ.frames.get(&frame.frame).ok_or_else(|| {
                CommandError::new(ErrorCode::BlenderError, "Missing occlusion frame")
            })?;
            for (name, row) in targets.iter().zip(rows) {
                if row.whole.visible > 0 || row.whole.pixels == 0 {
                    visible.insert(name[0].clone());
                }
            }
        }
        let visible = visible.iter().map(String::as_str).collect();
        for m in &meshes {
            let key = |kind: &str, triangle| Key {
                frame: frame.frame,
                objects: vec![m.name.clone()],
                kind: kind.into(),
                triangle,
            };
            if m.missing {
                self.observe(
                    Hit {
                        key: key("uv_missing", None),
                        value: 1.,
                        error: true,
                        bounds: m.bounds,
                        details: json!({}),
                    },
                    frame,
                    size,
                    &visible,
                );
            }
            for i in &m.issues {
                self.observe(
                    Hit {
                        key: key(i.kind, Some(i.triangle)),
                        value: i.value,
                        error: i.error,
                        bounds: Bounds::of(&m.triangle(i.triangle)),
                        details: if i.kind == "uv_density" || i.kind == "uv_anisotropy" {
                            json!({"ratio":i.value})
                        } else {
                            json!({})
                        },
                    },
                    frame,
                    size,
                    &visible,
                );
            }
        }
        for hit in hits {
            self.observe(hit, frame, size, &visible);
        }
        Ok(())
    }

    fn findings(self) -> Vec<Value> {
        let mut ranked = vec![];
        for ((objects, kind), track) in self.tracks {
            let Some(hit) = track.peak else {
                continue;
            };
            let pair = objects.len() == 2;
            let moving = objects.iter().any(|n| self.moving.contains(n));
            let constant = track.contact_frames == self.samples.len() && !track.changed;
            if pair
                && !moving
                && constant
                && (!track.visible || (!self.include_static && self.old.is_none()))
            {
                continue;
            }
            let mut row = hit.details;
            row["kind"] = json!(kind);
            row["objects"] = json!(objects);
            row["severity"] = json!(if hit.error { "error" } else { "warning" });
            row["frame"] = json!(hit.key.frame);
            row["first_frame"] = json!(track.frames.first());
            row["last_frame"] = json!(track.frames.last());
            row["frames_affected"] = json!(track.frames.len());
            if pair {
                row["motion"] = json!(if track.first_contact.as_ref() != self.samples.first() {
                    "appeared"
                } else if !moving && constant {
                    "static"
                } else if constant && self.samples.len() > 1 {
                    "constant"
                } else {
                    "animated"
                });
            } else if let Some(t) = hit.key.triangle {
                row["triangle"] = json!(t);
                row["triangle_samples"] = json!(track.count);
            }
            ranked.push((hit.error, hit.value, row));
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
        ranked.into_iter().map(|(_, _, row)| row).collect()
    }
}

fn pair(a: &Mesh, b: &Mesh, frame: i64, mm: f64, row: &Value) -> Option<Hit> {
    let crossings = row["intersecting_tris"].as_u64()?;
    let m = a.surface().measure(b.surface(), crossings, mm)?;
    let bounds = if let Some((lo, hi)) =
        super::v3_of(row.get("intersection_min")).zip(super::v3_of(row.get("intersection_max")))
    {
        Bounds(lo.into(), hi.into())
    } else {
        Bounds(a.bounds.0.max(b.bounds.0), a.bounds.1.min(b.bounds.1))
    };
    let kind = if crossings == 0 && (m.a_in_b != m.b_in_a) {
        "containment"
    } else {
        "clipping"
    };
    Some(Hit {
        key: Key {
            frame,
            objects: vec![a.name.clone(), b.name.clone()],
            kind: kind.into(),
            triangle: None,
        },
        value: m.max.unwrap_or(0.),
        error: true,
        bounds,
        details: json!({"intersecting_tris":crossings,"depth_mm":{"max":m.max,"p95":m.p95},"outline_mm":m.outline_mm,"a_in_b":m.a_in_b,"b_in_a":m.b_in_a}),
    })
}

pub(super) fn handle(ctx: &mut CommandContext<'_>, params: &Value) -> Result<Value, CommandError> {
    let mut scan = Scan {
        include_static: params["include_static"] == true,
        save: params.get("save_baseline").map(|_| vec![]),
        ..Default::default()
    };
    for pair in params["allowlist"].as_array().into_iter().flatten() {
        let a = pair["a"].as_str().unwrap_or_default();
        let b = pair["b"].as_str().unwrap_or_default();
        if a == b
            || pair["reason"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .is_empty()
        {
            return Err(validation(
                "Allowlist entries require two distinct names and a reason",
            ));
        }
        scan.allowed.insert((a.min(b).into(), a.max(b).into()));
    }
    if let Some(path) = params["baseline"].as_str() {
        let bytes = std::fs::read(path).map_err(|e| validation(format!("{path}: {e}")))?;
        let baseline: Snapshot = serde_json::from_slice(&bytes)
            .map_err(|e| validation(format!("Invalid baseline {path}: {e}")))?;
        if baseline.version != 1 {
            return Err(validation("Unsupported lint baseline version"));
        }
        scan.old = Some(baseline.entries.into_iter().collect());
    }
    let mut payload = serde_json::Map::new();
    for k in ["objects", "camera"] {
        if let Some(v) = params.get(k) {
            payload.insert(k.into(), v.clone());
        }
    }
    let hierarchy = Hierarchy::gather(ctx.engine)?;
    let gathered = gather_frames(ctx.engine, params, payload, frames(params)?)?;
    scan.samples = gathered.frames.iter().map(|f| f.frame).collect();
    for frame in &gathered.frames {
        scan.frame(
            ctx,
            params,
            &hierarchy,
            frame,
            [gathered.width, gathered.height],
        )?;
    }
    let snapshot = scan.save.take();
    let frames = scan.samples.clone();
    let mut findings = scan.findings();
    let errors = findings.iter().filter(|r| r["severity"] == "error").count();
    let warnings = findings.len() - errors;
    let ok = match params["fail_on"].as_str() {
        Some("error") => errors == 0,
        Some("warning") => findings.is_empty(),
        _ => true,
    };
    findings.truncate(params["top"].as_u64().unwrap_or(20) as usize);
    if let Some(dir) = params["crops"].as_str() {
        output::crops(ctx, dir, &mut findings)?;
    }
    if let (Some(entries), Some(path)) = (snapshot, params["save_baseline"].as_str()) {
        let bytes = serde_json::to_vec(&Snapshot {
            version: 1,
            entries,
        })
        .map_err(|e| validation(e.to_string()))?;
        output::write(ctx, path.as_ref(), &bytes)?;
    }
    Ok(json!({"ok":ok,"errors":errors,"warnings":warnings,"frames":frames,"findings":findings}))
}
