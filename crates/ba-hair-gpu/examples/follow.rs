//! Independent final-fibre audit: decode Blender PC2 columns, reconstruct
//! every released chord, and check swept capsules against posed triangles.
#[path = "common/correction.rs"]
mod correction;
#[path = "common/digest.rs"]
mod digest;
#[path = "common/mesh.rs"]
mod mesh;
use anyhow::{Context, Result, ensure};
use ba_hair_gpu::Contact;
use correction::ContactMap;
use glam::{Quat, Vec3};
use mesh::{Mesh, Wardrobe, read};
use serde::Deserialize;
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};
#[derive(Deserialize)]
struct Sample {
    origin: [f32; 3],
    rotation: [f32; 4],
}
#[derive(Deserialize)]
struct Packet {
    points: Vec<[f32; 3]>,
    frames: Vec<Sample>,
    surface: String,
    scale: f32,
    segments: usize,
    margin: f32,
}
struct Follower {
    base: usize,
    strand: usize,
    guide: usize,
    anchor: Vec3,
    steps: Vec<Vec3>,
}
struct Study {
    total: usize,
    correction: ContactMap,
    packet: Packet,
    frames: Vec<Vec3>,
    offsets: Vec<Vec3>,
    hair: Vec<Follower>,
    wardrobe: Wardrobe,
}
fn pc2(p: &Path, n: usize, frames: usize) -> Result<Vec<Vec3>> {
    let b = fs::read(p)?;
    let word = |k: usize| u32::from_le_bytes(b[k..k + 4].try_into().unwrap()) as usize;
    ensure!(
        b.len() == 32 + 12 * n * frames
            && &b[0..12] == b"POINTCACHE2\0"
            && word(12) == 1
            && word(16) == n
            && word(20) == 0
            && word(24) == 1065353216
            && word(28) == frames,
        "bad cache"
    );
    let floats: Vec<Vec3> = b[32..]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|v| Vec3::from(bytemuck::pod_read_unaligned::<[f32; 3]>(v)))
        .collect();
    ensure!(floats.iter().all(|v| v.is_finite()), "non-finite cache");
    Ok(floats)
}
fn sample(p: &[Vec3], mut x: f32) -> Vec3 {
    for w in p.windows(2) {
        let l = w[0].distance(w[1]);
        if x <= l {
            return w[0].lerp(w[1], x / l);
        }
        x -= l
    }
    *p.last().unwrap()
}
fn angle(p: &[Vec3], t: f32) -> f32 {
    let d = sample(p, t + 0.005) - sample(p, t - 0.005);
    d.truncate().length().atan2(-d.z).to_degrees()
}
fn stats(mut a: Vec<f32>) -> serde_json::Value {
    if a.is_empty() {
        return json!({"n":0});
    }
    a.sort_by(f32::total_cmp);
    let f = |x: f32| a[((a.len() - 1) as f32 * x).round() as usize];
    json!({"n":a.len(),"min":a[0],"p05":f(0.05),"median":f(0.5),"p95":f(0.95),"p99":f(0.99),"max":f(1.)})
}
impl Study {
    fn from(path: &Path) -> Result<Self> {
        let packet: Packet = serde_json::from_slice(&fs::read(path)?)?;
        let folder = Path::new(&packet.surface);
        ensure!(
            folder.components().count() == 1
                && matches!(
                    folder.components().next(),
                    Some(std::path::Component::Normal(_))
                ),
            "expected mesh folder next to packet"
        );
        ensure!(
            matches!(packet.segments, 16 | 32 | 64 | 128)
                && !packet.points.is_empty()
                && packet.points.len().is_multiple_of(packet.segments + 1)
                && !packet.frames.is_empty()
                && packet.scale > 0.,
            "invalid follower clock or topology"
        );
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(path.with_extension("pc2.json"))?)?;
        ensure!(
            receipt["schema"] == "baku.rod-cache/2"
                && receipt["packet"] == digest::digest(path)?["sha256"]
                && receipt["directors"] == digest::digest(&path.with_extension("frames.pc2"))?
                && receipt["offsets"] == digest::digest(&path.with_extension("pc2"))?,
            "stale packet or cache"
        );
        let dir = path.parent().context("no parent")?.join(folder);
        let n = packet.segments;
        let count = packet.points.len() / (n + 1);
        let wardrobe = Wardrobe::open(&dir)?;
        let id = read::<i32>(&dir.join("guide_id.bin"))?;
        let start = read::<i32>(&dir.join("offset.bin"))?;
        let anchors = read::<[f32; 3]>(&dir.join("guide_exit.bin"))?;
        let delta = read::<[f32; 3]>(&dir.join("material_edge.bin"))?;
        let address = read::<i32>(&dir.join("guide_edge.bin"))?;
        ensure!(
            start.len() == id.len() + 1
                && anchors.len() == id.len()
                && start[id.len()] as usize == delta.len()
                && delta.len() == address.len()
                && start[0] == 0
                && start.windows(2).all(|a| a[1] > a[0])
                && anchors.iter().flatten().all(|x| x.is_finite()),
            "mismatched follower map"
        );
        let mut hair = vec![];
        for (i, &key) in id.iter().enumerate() {
            if key < 0 {
                continue;
            }
            let guide = key as usize;
            let end = start[i + 1] as usize;
            ensure!(
                guide < count && end > n + start[i] as usize,
                "invalid guide address"
            );
            let steps = delta[end - n..end]
                .iter()
                .map(|v| Vec3::from(*v))
                .collect::<Vec<_>>();
            ensure!(
                steps.iter().enumerate().all(|(k, v)| v.is_finite()
                    && v.length() > 1e-6
                    && address[end - n + k] == (guide * n + k) as i32),
                "invalid material correspondence"
            );
            hair.push(Follower {
                base: end - n,
                strand: i,
                guide,
                anchor: Vec3::from(anchors[i]),
                steps,
            });
        }
        ensure!(!hair.is_empty(), "no moving fibres");
        let offsets = pc2(
            &path.with_extension("pc2"),
            count * (n + 1),
            packet.frames.len(),
        )?;
        let frames = pc2(
            &path.with_extension("frames.pc2"),
            count * n * 3,
            packet.frames.len(),
        )?;
        Ok(Self {
            total: delta.len(),
            correction: ContactMap::default(),
            packet,
            frames,
            offsets,
            hair,
            wardrobe,
        })
    }
    fn position(&self, i: usize, p: Vec3) -> Vec3 {
        let frame = &self.packet.frames[i];
        Vec3::from(frame.origin)
            + Quat::from_array(frame.rotation).normalize() * (p * self.packet.scale)
    }
    fn guide(&self, i: usize, g: usize) -> Vec<Vec3> {
        let d = &self.packet;
        (0..=d.segments)
            .map(|k| {
                let index = (d.segments + 1) * g + k;
                let p = Vec3::from(d.points[index]) / d.scale
                    + self.offsets[i * d.points.len() + index];
                self.position(i, p)
            })
            .collect()
    }
    fn transported(&self, i: usize, h: &Follower, k: usize) -> Vec3 {
        let d = &self.packet;
        let index = ((i * d.points.len() / (d.segments + 1) + h.guide) * d.segments + k) * 3;
        let e = h.steps[k];
        let b = &self.frames[index..index + 3];
        (b[0] * e.x + b[1] * e.y + b[2] * e.z).normalize() * e.length()
    }
    fn adjusted(&self, i: usize, h: &Follower, k: usize) -> Vec3 {
        let d = self.transported(i, h, k);
        (d + self.correction.offset(i, h.base + k)).normalize() * h.steps[k].length()
    }
    fn fit(&self, i: usize, pad: f32) -> Result<Vec<(u32, Vec3)>> {
        let d = &self.packet;
        let pose = &d.frames[i];
        let geometry = self.wardrobe.geometry(i)?;
        let mesh = self
            .wardrobe
            .interval(&geometry, &geometry, Vec3::from(d.frames[0].origin));
        let r = Quat::from_array(pose.rotation).normalize();
        let mut residuals = vec![];
        for h in &self.hair {
            let mut pos = self.position(i, h.anchor);
            for k in 0..d.segments {
                let edge = self.transported(i, h, k);
                let w = r * edge * d.scale;
                let movement = mesh.slide(pos, w, pad);
                if w.distance_squared(movement) > 1e-16 {
                    residuals.push((
                        (h.base + k) as u32,
                        r.conjugate() * (movement - w) / d.scale,
                    ));
                }
                pos += movement;
            }
        }
        Ok(residuals)
    }
    // Continuous contact can first occur at the inside of a chord on a
    // rolled collar even when all four endpoint samples are outside. Retain a
    // support patch on BOTH sides of the interval. Distribute the impulse
    // up the preceding free chords instead of pulling on an anchored point.
    fn violations(&self, i: usize, selected: &[usize]) -> Result<Vec<(usize, usize, Vec3)>> {
        let d = &self.packet;
        let j = i.saturating_sub(1);
        let mesh = self.wardrobe.interval(
            &self.wardrobe.geometry(j)?,
            &self.wardrobe.geometry(i)?,
            Vec3::from(d.frames[0].origin),
        );
        let mut fixes = vec![];
        for &index in selected {
            let h = &self.hair[index];
            let mut x = h.anchor;
            let mut y = x;
            let mut a = self.position(j, x);
            let mut b = self.position(i, y);
            for k in 0..d.segments {
                x += self.adjusted(j, h, k);
                y += self.adjusted(i, h, k);
                let c = self.position(j, x);
                let e = self.position(i, y);
                if mesh.sweep([a, c], [b, e], 0.0001).0 != Contact::Clear {
                    let p = (b + e) * 0.5;
                    let n = mesh.nearest(p, 0.012, false).map_or(Vec3::Y, |v| v.normal);
                    // The outward chart direction disambiguates the two sides of a
                    // thin open edge; smooth the normal when crossing a trim seam.
                    fixes.push((index, k, (n + Vec3::Y * 1.5).normalize()));
                    break;
                }
                a = c;
                b = e;
            }
        }
        Ok(fixes)
    }
    fn resolve(&mut self, mut sparse: Vec<Vec<(u32, Vec3)>>) -> Result<()> {
        use std::collections::{BTreeMap, BTreeSet};
        let count = self.packet.frames.len();
        let mut selected: Vec<_> = (0..self.hair.len()).collect();
        for iteration in 0..=8 {
            self.correction = ContactMap::compress(&sparse, self.total);
            let next = AtomicUsize::new(0);
            let fixes = std::sync::Mutex::new(Vec::new());
            thread::scope(|s| -> Result<()> {
                let mut handles = vec![];
                for _ in 0..10 {
                    handles.push(s.spawn(|| -> Result<()> {
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= count {
                                break;
                            }
                            let patch = self.violations(i, &selected)?;
                            fixes.lock().unwrap().push((i, patch));
                        }
                        Ok(())
                    }));
                }
                for handle in handles {
                    handle.join().unwrap()?
                }
                Ok(())
            })?;
            let mut edits = vec![BTreeMap::new(); count];
            let mut ids = BTreeSet::new();
            let mut ordered = fixes.into_inner().unwrap();
            ordered.sort_by_key(|(i, _)| *i);
            for (f, list) in ordered {
                for (index, k, n) in list {
                    let h = &self.hair[index];
                    ids.insert(index);
                    let start = k.saturating_sub(5);
                    let distance = 0.00135 / (k + 1 - start) as f32;
                    for (i, edit) in edits
                        .iter_mut()
                        .enumerate()
                        .take(f + 4)
                        .skip(f.saturating_sub(4))
                    {
                        let w = 1. - ((i as f32 + 0.5 - f as f32).abs() - 0.5) * 0.25;
                        let q = Quat::from_array(self.packet.frames[i].rotation).normalize();
                        for j in start..=k {
                            let a = (h.base + j) as u32;
                            let delta = self.adjusted(i, h, j);
                            let l = delta.length();
                            let d = delta / l;
                            let local = q.conjugate() * n;
                            let target = (d
                                + (local - d * d.dot(local)) * ((w * distance / l).min(0.09)))
                            .normalize()
                                * l;
                            let candidate = target - self.transported(i, h, j);
                            let entry = edit.entry(a).or_insert((0., Vec3::ZERO));
                            if w > entry.0 {
                                *entry = (w, candidate)
                            }
                        }
                    }
                }
            }
            eprintln!(
                "continuous slide iteration {iteration}: {} affected followers",
                ids.len()
            );
            if ids.is_empty() {
                return Ok(());
            }
            selected = ids.into_iter().collect();
            for (row, edit) in sparse.iter_mut().zip(edits) {
                if edit.is_empty() {
                    continue;
                }
                row.retain(|(key, _)| !edit.contains_key(key));
                row.extend(edit.into_iter().map(|(key, (_, d))| (key, d)));
            }
        }
        anyhow::bail!("unresolved swept garment/band contact")
    }
    fn supports(&self, i: usize, mesh: &Mesh) -> serde_json::Value {
        let d = &self.packet;
        let mut angles = vec![];
        let mut gaps = vec![];
        let mut supported = 0;
        let mut ids = vec![];
        let mut last_points = vec![];
        for g in 0..d.points.len() / (d.segments + 1) {
            let p = self.guide(i, g);
            let mut s = 0.;
            let mut last = None;
            let mut closest = 1e3f32;
            for x in p.windows(2) {
                s += x[0].distance(x[1]);
                let mut local = 1e3f32;
                for t in [0., 0.33, 0.66, 1.] {
                    let point = x[0].lerp(x[1], t);
                    if let Some(m) = mesh.nearest(point, 0.006, true) {
                        let gap = point.distance(m.point);
                        if !m.skin && m.gap.is_finite() && m.normal.is_finite() {
                            local = local.min(gap)
                        }
                    }
                }
                closest = closest.min(local);
                if local < d.margin + 0.0001 {
                    last = Some(s);
                }
            }
            if let Some(l) = last {
                supported += 1;
                gaps.push(1000. * closest);
                if l + 0.035 <= s {
                    let a = angle(&p, l + 0.03);
                    angles.push(a);
                    ids.push(g);
                    last_points.push([l, a]);
                }
            }
        }
        json!({"supported":supported,"eligible":angles.len(),"over45":angles.iter().filter(|&&x|x>45.).count(),"theta":stats(angles),"gap_mm":stats(gaps),"ids":ids,"last":last_points})
    }
    fn interval(&self, i: usize, step: usize) -> Result<serde_json::Value> {
        let time = Instant::now();
        let d = &self.packet;
        let j = i.saturating_sub(1);
        let mesh = self.wardrobe.interval(
            &self.wardrobe.geometry(j)?,
            &self.wardrobe.geometry(i)?,
            Vec3::from(d.frames[0].origin),
        );
        let mut errors = vec![];
        let mut all = vec![];
        let mut angles = vec![];
        let mut falls = vec![];
        let mut total = 0;
        let (mut hits, mut unresolved, mut skin, mut first) = (0, 0, 0, vec![]);
        let mut worst = 0f32;
        let mut bad = 0;
        let mut witness = vec![];
        for h in self.hair.iter().step_by(step) {
            let mut bound = h.anchor;
            let mut earlier = bound;
            let mut start = self.position(i, bound);
            let mut old = self.position(j, earlier);
            let mut prev = Vec::with_capacity(d.segments + 1);
            prev.push(start);
            let (mut arc, mut l0) = (0., 0.);
            for (k, &rest) in h.steps.iter().enumerate() {
                let before = bound;
                bound += self.adjusted(i, h, k);
                earlier += self.adjusted(j, h, k);
                let now = self.position(i, bound);
                let then = self.position(j, earlier);
                let (status, body) = mesh.sweep([old, then], [start, now], 0.00006);
                if status != Contact::Clear {
                    if first.len() < 3 {
                        first.push(json!([h.strand, k, body, now.to_array()]))
                    }
                    if status == Contact::Unresolved {
                        unresolved += 1
                    } else if body {
                        skin += 1
                    } else {
                        hits += 1
                    }
                }
                let l = bound.distance(before);
                let b = rest.length();
                let pct = (l / b - 1.).abs() * 100.;
                worst = worst.max(pct);
                if pct > 1. {
                    bad += 1
                }
                total += 1;
                arc += l;
                l0 += b;
                errors.push(pct);
                if h.strand == 29801 {
                    witness.push([k as f32, l * 1000., b * 1000., pct]);
                }
                prev.push(now);
                start = now;
                old = then;
            }
            angles.push(angle(&prev, 0.03));
            falls.push(1000. * (prev[0].z - sample(&prev, 0.03).z));
            all.push((arc / l0 - 1.).abs() * 100.);
        }
        let mut guide_hits = 0;
        let mut guide_unknown = 0;
        let mut touched = vec![];
        for g in 0..d.points.len() / (d.segments + 1) {
            let a = self.guide(j, g);
            let b = self.guide(i, g);
            for k in 0..d.segments {
                let (hit, skin) = mesh.sweep([a[k], a[k + 1]], [b[k], b[k + 1]], 0.000035);
                match hit {
                    Contact::Clear => {}
                    Contact::Hit => guide_hits += 1,
                    Contact::Unresolved => guide_unknown += 1,
                }
                if hit != Contact::Clear && touched.len() < 3 {
                    touched.push((g, k, skin));
                }
            }
        }
        let support = if i == 0 {
            self.supports(i, &mesh)
        } else {
            serde_json::Value::Null
        };
        Ok(
            json!({"f":i+1,"guide_hits":guide_hits,"guide_unresolved":guide_unknown,"guide_witness":touched,"sweeps":total,"garment":hits,"skin":skin,"unresolved":unresolved,"first":first,"worst":worst,"over1":bad,
  "strain":stats(errors),"arc":stats(all),"theta":stats(angles),"drop":stats(falls),"support":support,"sample29801":witness,"wall":time.elapsed().as_secs_f64()}),
        )
    }
}
fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    ensure!(
        args.len() >= 3,
        "follow TAKE.json OUT.json [stride] [frame ...]"
    );
    let mut scene = Study::from(Path::new(&args[1]))?;
    let step = args
        .get(3)
        .map(|x| x.parse::<usize>())
        .transpose()?
        .unwrap_or(1);
    ensure!(step != 0, "zero stride");
    let frames: Vec<_> = if args.len() > 4 {
        args[4..]
            .iter()
            .map(|f| {
                f.parse::<usize>()
                    .ok()
                    .and_then(|x| x.checked_sub(1))
                    .unwrap_or(usize::MAX)
            })
            .collect()
    } else {
        (0..scene.packet.frames.len()).collect()
    };
    ensure!(
        frames.iter().all(|&f| f < scene.packet.frames.len()),
        "frame out of range"
    );
    let pad: f32 = std::env::var("HAIR_SLIDE_MM")
        .unwrap_or_else(|_| "0".into())
        .parse()?;
    if pad > 0. {
        ensure!(pad <= 2.0, "excessive contact clearance");
        let fetch = AtomicUsize::new(0);
        let fitted = std::sync::Mutex::new(vec![Vec::new(); scene.packet.frames.len()]);
        let start = Instant::now();
        thread::scope(|s| -> Result<()> {
            let mut threads = vec![];
            for _ in 0..10 {
                threads.push(s.spawn(|| -> Result<()> {
                    loop {
                        let i = fetch.fetch_add(1, Ordering::Relaxed);
                        if i >= scene.packet.frames.len() {
                            break;
                        }
                        let delta = scene.fit(i, pad * 0.001)?;
                        fitted.lock().unwrap()[i] = delta;
                    }
                    Ok(())
                }))
            }
            for t in threads {
                t.join().unwrap()?
            }
            Ok(())
        })?;
        scene.resolve(fitted.into_inner().unwrap())?;
        eprintln!(
            "Slide: {} sparse edges in {:.3} s",
            scene.correction.indices.len(),
            start.elapsed().as_secs_f64()
        );
    }
    if pad == 0. {
        let input = Path::new(&args[1]);
        let header = input.with_extension("slide.json");
        if header.exists() {
            let info: serde_json::Value = serde_json::from_slice(&fs::read(&header)?)?;
            let keys = input.with_extension("slide.idx");
            let binary = input.with_extension("slide.pc2");
            ensure!(
                info["schema"] == "baku.slide/1"
                    && info["request"] == digest::digest(input)?
                    && info["driver"] == digest::digest(&input.with_extension("frames.pc2"))?
                    && info["keys"] == digest::digest(&keys)?
                    && info["directions"] == digest::digest(&binary)?,
                "contact cache identity mismatch"
            );
            let indices: Vec<u32> = read(&keys)?;
            let mut slots = vec![0; scene.total];
            for (i, &index) in indices.iter().enumerate() {
                ensure!(
                    (index as usize) < scene.total && slots[index as usize] == 0,
                    "invalid contact address"
                );
                slots[index as usize] = i + 1;
            }
            let samples = pc2(&binary, indices.len() + 1, scene.packet.frames.len())?;
            scene.correction = ContactMap {
                indices,
                slots,
                samples,
            };
        }
    }
    let next = AtomicUsize::new(0);
    let results = std::sync::Mutex::new(vec![]);
    thread::scope(|s| -> Result<()> {
        let mut handles = vec![];
        for _ in 0..frames.len().min(10) {
            handles.push(s.spawn(|| -> Result<()> {
                loop {
                    let l = next.fetch_add(1, Ordering::Relaxed);
                    if l >= frames.len() {
                        break;
                    }
                    let row = scene.interval(frames[l], step)?;
                    eprintln!(
                        "{}: {} garment, {} skin, {} unresolved, {}s",
                        row["f"], row["garment"], row["skin"], row["unresolved"], row["wall"]
                    );
                    results.lock().unwrap().push(row);
                }
                Ok(())
            }));
        }
        for h in handles {
            h.join().unwrap()?
        }
        Ok(())
    })?;
    let mut rows = results.into_inner().unwrap();
    rows.sort_by_key(|r| r["f"].as_u64());
    fs::write(&args[2], serde_json::to_vec(&rows)?)?;
    if pad > 0. && step == 1 && args.len() == 4 {
        ensure!(
            rows.iter().all(|r| r["guide_hits"] == 0
                && r["guide_unresolved"] == 0
                && r["garment"] == 0
                && r["skin"] == 0
                && r["unresolved"] == 0
                && r["worst"].as_f64().unwrap() < 0.1),
            "invalid swept groom, see report"
        );
        scene
            .correction
            .publish(Path::new(&args[1]), scene.packet.frames.len())?;
    }
    Ok(())
}
