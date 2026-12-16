//! Open picture-clock take bundles. The source index preserves handles and edit decisions.
use crate::{Profile, Project, Timeline, color, mix, picture::Cut, sound};
use anyhow::{Result, bail, ensure};
use exr::prelude::{Encoding, Image, SpecificChannels, Vec2, WritableImage, f16};
use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn write_plate(path: &Path, img: &image::RgbImage) -> Result<()> {
    let lut: [_; 256] = std::array::from_fn(|i| f16::from_f64(color::srgb_eotf(i as u8)));
    let channels = SpecificChannels::rgba(|Vec2(x, y): Vec2<usize>| {
        let [r, g, b] = img.get_pixel(x as u32, y as u32).0.map(|v| lut[v as usize]);
        (r, g, b, f16::ONE)
    });
    Image::from_encoded_channels(
        (img.width() as usize, img.height() as usize),
        Encoding::SMALL_LOSSLESS,
        channels,
    )
    .write()
    .to_file(path)?;
    Ok(())
}

fn write_take(
    dir: &Path,
    t: &Timeline,
    available: [i32; 2],
    files: &[String],
    events: &[Value],
    audio: &[Value],
) -> Result<()> {
    let bytes = serde_json::to_vec(
        &json!({"schema":"baku.take/1","size":t.canvas,"rate":t.rate,
        "available":available,"frame_origin":available[0],"passes":{"plate":{"files":files}},
        "events":events,"audio":audio}),
    )?;
    fs::write(dir.join("take.json"), bytes)?;
    Ok(())
}

// Every file starts at record sample zero. Pad through the last fractional
// sample so readers deriving duration from the WAV retain the final picture.
fn stems(project: &Project, t: &Timeline, dir: &Path) -> Result<Vec<Value>> {
    if t.stems.is_empty() {
        return Ok(vec![]);
    }
    let n = usize::try_from(t.samples()?)?;
    let cover = (u128::from(t.end()) * 48_000 * u128::from(t.rate.den)).div_ceil(t.rate.num.into());
    let mut waves = BTreeMap::new();
    let mut writers = BTreeMap::new();
    let spec = WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    for (i, s) in t.stems.iter().filter(|s| mix::active(s, 0, n)).enumerate() {
        if !waves.contains_key(&s.sha256) {
            waves.insert(s.sha256.clone(), sound::wave(project, s)?);
        }
        ensure!(
            s.source_in + s.samples <= waves[&s.sha256].len() as u64 / 2,
            "short WAV: {}",
            s.id
        );
        ensure!(
            cover * 6 + 128 <= u32::MAX as u128,
            "stem {} exceeds RIFF size",
            s.id
        );
        let name = format!("stem-{i}.wav");
        let mut writer = WavWriter::create(dir.join(&name), spec)?;
        for _ in 0..s.at.max(0) * 2 {
            writer.write_sample(0i32)?;
        }
        writers.insert(s.id.as_str(), (writer, name, s.role));
    }
    if writers.is_empty() {
        return Ok(vec![]);
    }
    let mut state = mix::MixState::default();
    for start in (0..n).step_by(sound::BLOCK) {
        mix::mix_tapped(
            &t.stems,
            |s| waves.get(&s.sha256).map(Vec::as_slice),
            start as u64,
            (n - start).min(sound::BLOCK),
            n as u64,
            &mut state,
            |s, _, pair| {
                let w = &mut writers.get_mut(s.id.as_str()).unwrap().0;
                for v in pair {
                    ensure!(
                        v.abs() <= 1.,
                        "stem {} exceeds PCM24 full scale before mastering",
                        s.id
                    );
                    w.write_sample(((v * 8388608.).round() as i32).min(8388607))?;
                }
                Ok(())
            },
        )?;
    }
    let mut audio = vec![];
    for (id, (mut w, name, role)) in writers {
        let samples = u64::try_from(cover)?;
        for _ in u64::from(w.duration())..samples {
            w.write_sample(0i32)?;
            w.write_sample(0i32)?;
        }
        w.finalize()?;
        audio.push(
            json!({"id":id,"path":name,"role":role,"sample_rate":48_000,"channels":2,
            "codec":"pcm_s24le","samples":samples,"start_offset_samples":0,
            "sha256":ba_frames::file_hash(&dir.join(&name))?}),
        );
    }
    Ok(audio)
}

impl Project {
    /// Stage in a private sibling directory; publish under the revision lease.
    pub fn export_take(&self, out: &Path, expected: Option<u64>) -> Result<Value> {
        let t = self.snapshot()?;
        ensure!(
            expected.is_none_or(|r| r == t.revision),
            "REV_CONFLICT: stale export"
        );
        t.validate()?;
        ensure!(!out.try_exists()?, "expected a new take directory");
        ensure!(t.end() > 0, "cannot export an empty timeline");
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let tree = tempfile::Builder::new()
            .prefix("baku-")
            .tempdir_in(parent)?;
        compose(self, &t, tree.path())?;
        self.promote(&t, || {
            ensure!(!out.try_exists()?, "destination already exists");
            fs::rename(tree.path(), out)?;
            Ok(())
        })?;
        let _ = tree.keep();
        Ok(
            json!({"path":out,"revision":t.revision,"take":out.join("take.json"),
            "sources":out.join("sources.json"),"rate":t.rate,"frames":t.end(),"clips":t.clips.len()}),
        )
    }
}

fn compose(p: &Project, t: &Timeline, dir: &Path) -> Result<()> {
    let mut shots = BTreeMap::new();
    for c in &t.clips {
        let i = shots.len();
        shots.entry(&c.shot).or_insert_with(|| format!("shot-{i}"));
    }
    let cut = Cut::resolve(
        p,
        t,
        &mut |_, frames, _| {
            bail!("render missing scene frames {frames:?} to the shared store first")
        },
        true,
    )?;
    let mut index = json!({});
    for (shot, key) in &shots {
        let take = t.selected(shot)?;
        let [a, b] = take.available;
        let folder = dir.join(key);
        fs::create_dir(&folder)?;
        let events = take
            .events
            .iter()
            .map(serde_json::to_value)
            .collect::<serde_json::Result<Vec<_>>>()?;
        let mut files = vec![];
        for source in a..b {
            let name = format!("{source}.exr");
            write_plate(&folder.join(&name), &cut.source_image(shot, source)?)?;
            files.push(name);
        }
        write_take(&folder, t, take.available, &files, &events, &[])?;
        index[key] =
            json!({"shot":shot,"pick":t.shots[*shot].pick,"manifest":format!("{key}/take.json")});
    }
    fs::write(
        dir.join("sources.json"),
        serde_json::to_vec(&json!({"shots":index,"clips":t.clips}))?,
    )?;
    let spans = cut.spans();
    let mut files = vec![];
    let mut events = vec![];
    let mut ids = BTreeSet::new();
    for c in &t.clips {
        let key = &shots[&c.shot];
        let [a, b] = c.at;
        let take = t.selected(&c.shot)?;
        for frame in a..b {
            let source = c.source_at(frame)?;
            let span = spans[spans.partition_point(|s| s.at[1] <= frame)];
            if span.join {
                let name = format!("join-{frame}.exr");
                write_plate(
                    &dir.join(&name),
                    &cut.image(span, frame, Profile::Sdr.video(t))?,
                )?;
                files.push(name);
            } else {
                files.push(format!("{key}/{source}.exr"));
            }
            let start = take.events.partition_point(|e| e.source_frame < source);
            for e in take.events[start..]
                .iter()
                .take_while(|e| e.source_frame == source)
            {
                // Preserve phase and signed sample displacement independently.
                // Repeated pictures need unique occurrence IDs.
                let mut event = serde_json::to_value(e)?;
                event["source_frame"] = json!(frame);
                event["meta"] = json!({"source_frame":e.source_frame,"clip":c.id,"event":e.id});
                let mut id = e.id.clone();
                let mut n = ids.len();
                while !ids.insert(id.clone()) {
                    id = format!("hit.{n}");
                    n += 1;
                }
                event["id"] = json!(id);
                events.push(event);
            }
        }
    }
    let audio = stems(p, t, dir)?;
    write_take(
        dir,
        t,
        [0, i32::try_from(t.end())?],
        &files,
        &events,
        &audio,
    )
}
