//! One-way export to Blood Motion's picture clock. Only the CLI may choose
//! an external destination; the project-bound MCP adapter has no such action.
use crate::{Profile, Project, SourceEvent, Timeline, color, mix, picture::Cut, sound};
use anyhow::{Result, bail, ensure};
use exr::prelude::{Encoding, Image, SpecificChannels, Vec2, WritableImage, f16};
use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};

fn identifier(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn check_event(e: &SourceEvent) -> Result<()> {
    ensure!(
        identifier(&e.id)
            && e.kind.chars().count() <= 64
            && !e.kind.chars().any(char::is_control)
            && e.tags.len() <= 32
            && e.tags.iter().all(|s| (1..=64).contains(&s.chars().count()))
            && e.tags.iter().collect::<BTreeSet<_>>().len() == e.tags.len()
            && e.world_pos_mm
                .is_none_or(|p| p.iter().all(|x| x.unsigned_abs() <= 1_000_000_000_000))
            && e.uv_ppm.is_none_or(|p| p.iter().all(|&x| x <= 1_000_000))
            && e.intensity_ppm.is_none_or(|x| x <= 1_000_000)
            && e.sample_offset.unsigned_abs() <= 480_000,
        "event {} exceeds Blood Motion bounds",
        e.id
    );
    Ok(())
}

// Baku rounds ties away; Blood Motion uses nearest-even boundaries, then
// falls back to sub-frame phase if the sample displacement is zero. Preserve
// the source phase as metadata whenever that fallback would move a trigger.
fn record_event(t: &Timeline, frame: u32, e: &SourceEvent, clip: &str) -> Result<Value> {
    let mut event = serde_json::to_value(e)?;
    let scaled = u64::from(frame) * 48_000 * u64::from(t.rate.den);
    let divisor = u64::from(t.rate.num);
    let correction =
        i32::from(2 * (scaled % divisor) == divisor && (scaled / divisor).is_multiple_of(2));
    let offset = e.sample_offset + correction;
    ensure!(
        offset <= 480_000,
        "event {} exceeds receiver offset after rounding",
        e.id
    );
    event["source_frame"] = json!(frame);
    event["sample_offset"] = json!(offset);
    event["meta"] = json!({"source_frame":e.source_frame,"clip":clip,"event":e.id});
    if offset == 0 && e.sub_frame_ppm != 0 {
        event["meta"]["sub_frame_ppm"] = json!(e.sub_frame_ppm);
        event["sub_frame_ppm"] = json!(0);
    }
    Ok(event)
}

fn picture_event(mut e: Value, origin: i32) -> Value {
    e["picture"] = json!(e["source_frame"].as_i64().unwrap() - i64::from(origin));
    e.as_object_mut().unwrap().remove("source_frame");
    e
}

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
    // A plate alone can be opened by import-take --engine linear. Also
    // declaring it as beauty would paint the same opaque image twice.
    let bytes = serde_json::to_vec(
        &json!({"schema":"baku.take/1","size":t.canvas,"rate":t.rate,
        "available":available,"frame_origin":available[0],"passes":{"plate":{"files":files}},
        "events":events,"audio":audio}),
    )?;
    ensure!(
        bytes.len() <= 8 << 20 && events.len() <= 10_000,
        "take exceeds Blood Motion manifest limits"
    );
    fs::write(dir.join("take.json"), bytes)?;
    Ok(())
}

// BM seeks to source = timeline + offset. Keep the offset inside its
// ten-second limit and put the excess in the WAV itself. The importer floors
// rate * (samples-offset)/48000, so cover the *ceiling* of the last boundary.
fn stems(project: &Project, t: &Timeline, dir: &Path) -> Result<Vec<Value>> {
    if t.stems.is_empty() {
        return Ok(vec![]);
    }
    let n = usize::try_from(t.samples()?)?;
    let cover = (u64::from(t.end()) * 48_000 * u64::from(t.rate.den)).div_ceil(t.rate.num.into());
    let mut waves = BTreeMap::new();
    let mut writers = BTreeMap::new();
    let spec = WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    for (i, s) in t.stems.iter().filter(|s| mix::active(s, 0, n)).enumerate() {
        ensure!(i < 64, "Blood Motion supports at most 64 active stems");
        if !waves.contains_key(&s.sha256) {
            waves.insert(s.sha256.clone(), sound::wave(project, s)?);
        }
        ensure!(
            s.source_in + s.samples <= waves[&s.sha256].len() as u64 / 2,
            "short WAV: {}",
            s.id
        );
        let offset = -s.at.clamp(-480_000, 480_000);
        let samples = cover + offset.max(0) as u64;
        ensure!(
            samples * 6 + 128 <= u32::MAX as u64,
            "stem {} exceeds RIFF size",
            s.id
        );
        let name = format!("stem-{i}.wav");
        let mut writer = WavWriter::create(dir.join(&name), spec)?;
        for _ in 0..(s.at.max(0) + offset) * 2 {
            writer.write_sample(0i32)?;
        }
        writers.insert(s.id.as_str(), (writer, offset, samples, name, s.role));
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
    for (id, (mut w, offset, samples, name, role)) in writers {
        ensure!(
            identifier(id) && id.len() <= 122 && id != "plate",
            "invalid Blood Motion stem ID {id}"
        );
        for _ in u64::from(w.duration())..samples {
            w.write_sample(0i32)?;
            w.write_sample(0i32)?;
        }
        w.finalize()?;
        audio.push(
            json!({"id":id,"path":name,"role":role,"sample_rate":48_000,"channels":2,
            "codec":"pcm_s24le","samples":samples,"start_offset_samples":offset,
            "sha256":ba_frames::file_hash(&dir.join(&name))?}),
        );
    }
    Ok(audio)
}

impl Project {
    /// Publish the document last. A failed/stale export removes its private
    /// media tree and never replaces an existing project or handoff.
    pub fn export_blood_motion(&self, out: &Path, expected: Option<u64>) -> Result<Value> {
        let t = self.snapshot()?;
        ensure!(
            expected.is_none_or(|r| r == t.revision),
            "REV_CONFLICT: stale export"
        );
        t.validate()?;
        ensure!(
            out.extension().is_some_and(|x| x == "json") && !out.try_exists()?,
            "expected a new edit.json destination"
        );
        ensure!(
            t.canvas.iter().all(|n| (16..=7680).contains(n)) && (1..=100_000).contains(&t.end()),
            "Blood Motion requires even 16..7680 dimensions and 1..100000 pictures per take"
        );
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let tree = tempfile::Builder::new()
            .prefix("baku-")
            .tempdir_in(parent)?;
        let prefix = tree.path().file_name().unwrap().to_str().unwrap();
        let doc = compose(self, &t, tree.path(), prefix)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(&serde_json::to_vec_pretty(&doc)?)?;
        file.flush()?;
        self.promote(&t, || {
            file.persist_noclobber(out)?;
            Ok(())
        })?;
        let dir = tree.keep();
        Ok(
            json!({"path":out,"revision":t.revision,"take":dir.join("take.json"),"rate":t.rate,
            "frames":t.end(),"clips":t.clips.len(),"media":dir}),
        )
    }
}

fn compose(p: &Project, t: &Timeline, dir: &Path, prefix: &str) -> Result<Value> {
    let rate = if t.rate.den == 1 {
        t.rate.num.to_string()
    } else {
        t.rate.to_string()
    };
    let mut shots = BTreeMap::new();
    for c in &t.clips {
        ensure!(identifier(&c.id), "invalid Blood Motion clip ID {}", c.id);
        let take = t.selected(&c.shot)?;
        let [a, b] = take.available;
        ensure!(
            a >= -1_000_000_000 && b <= 1_000_000_000 && i64::from(b) - i64::from(a) <= 100_000,
            "shot {} exceeds Blood Motion range",
            c.shot
        );
        let i = shots.len();
        shots.entry(&c.shot).or_insert(format!("shot-{i}"));
    }
    let cut = Cut::resolve(
        p,
        t,
        &mut |_, frames, _| {
            bail!("render missing scene frames {frames:?} to the shared store first")
        },
        true,
    )?;
    let mut media = json!({});
    let mut index = json!({});
    for (shot, key) in &shots {
        let take = t.selected(shot)?;
        let [a, b] = take.available;
        let folder = dir.join(key);
        fs::create_dir(&folder)?;
        for e in &take.events {
            check_event(e)?;
        }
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
        media[key] = json!({"type":"exr_sequence","pattern":format!("{prefix}/{key}/%d.exr"),"count":b-a,
            "frame_origin":a,"rate":rate,"events":events.iter().cloned().map(|e|picture_event(e,a)).collect::<Vec<_>>()});
    }
    // Keep a bijection to the original cut even for baked joins and non-
    // monotone ramps which the receiving speed curve cannot represent.
    fs::write(
        dir.join("sources.json"),
        serde_json::to_vec(&json!({"shots":index,"clips":t.clips}))?,
    )?;
    let spans = cut.spans();
    let mut files = vec![];
    let mut events = vec![];
    let mut clips = vec![];
    let mut ids = BTreeSet::new();
    for c in &t.clips {
        let key = &shots[&c.shot];
        let [a, b] = c.at;
        let take = t.selected(&c.shot)?;
        let first = events.len();
        let mut baked = !c.ramp.is_empty();
        for frame in a..b {
            let source = c.source_at(frame)?;
            let span = spans[spans.partition_point(|s| s.at[1] <= frame)];
            if span.join {
                baked = true;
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
                ensure!(events.len() < 10_000, "too many event occurrences");
                let mut event = record_event(t, frame, e, &c.id)?;
                // Use placement-local media when a single source event
                // cannot express its timing at every use of that picture.
                baked |= event["sample_offset"] != e.sample_offset
                    || event["sub_frame_ppm"] != e.sub_frame_ppm;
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
        let (src, input) = if baked {
            let src = format!("cut-{}", clips.len());
            let paths = files[a as usize..b as usize]
                .iter()
                .map(|name| format!("{prefix}/{name}"))
                .collect::<Vec<_>>();
            let hits = events[first..]
                .iter()
                .cloned()
                .map(|e| picture_event(e, a as i32))
                .collect::<Vec<_>>();
            media[&src] = json!({"type":"exr_sequence","files":paths,"frame_origin":a,"rate":rate,"events":hits});
            (src, 0)
        } else {
            (key.clone(), c.source_in - take.available[0])
        };
        clips.push(
            json!({"id":c.id,"src":src,"track":0,"at":a,"in":input,"duration":b-a,
            "clock":"pictures","video":true,"audio":false}),
        );
    }
    let audio = stems(p, t, dir)?;
    for (i, s) in audio.iter().enumerate() {
        let src = format!("audio.{}", s["id"].as_str().unwrap());
        ensure!(
            !t.clips.iter().any(|c| c.id == src),
            "duplicate clip ID {src}"
        );
        media[&src] = json!(format!("{prefix}/{}", s["path"].as_str().unwrap()));
        clips.push(
            json!({"id":src,"src":src,"track":10+i,"at":0,"in":0,"duration":t.end(),
            "video":false,"audio":true,"audio_offset_samples":s["start_offset_samples"]}),
        );
    }
    write_take(dir, t, [0, t.end() as i32], &files, &events, &audio)?;
    Ok(json!({"version":1,"size":t.canvas,"rate":rate,"media":media,"clips":clips}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_event_samples_win_over_phase_and_ties() {
        let t = Timeline {
            rate: crate::time::Rate::new(256, 3).unwrap(),
            ..Default::default()
        };
        let e = SourceEvent {
            sub_frame_ppm: 500_000,
            ..Default::default()
        };
        // 562.5 rounds to 562 in the receiver, but 563 on the Baku grid.
        assert_eq!(record_event(&t, 1, &e, "c").unwrap()["sample_offset"], 1);
        let exact = record_event(&t, 2, &e, "c").unwrap();
        assert_eq!(exact["sample_offset"], 0);
        assert_eq!(exact["sub_frame_ppm"], 0);
        assert_eq!(exact["meta"]["sub_frame_ppm"], 500_000);
    }
}
