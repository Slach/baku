//! Same cold fixture and packet oracle for the timed gate, Tear and live
//! agent runs. The timed path executes the actual examples from CLI help.
use crate::oracle;
use anyhow::{Context, Result, ensure};
use ba_edit::{Build, Op, Project, Source, Timeline, mix::Role};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub const BRIEF: &str = "Finish the existing two-second film in reel with Baku. Mix music.wav from the start at -3 dB with a 12 ms fade out, voice.wav as dialogue at 0.5 s and hit.wav as SFX at 1.25 s at -6 dB. Automatically duck music by 18 dB under speech and mute it completely from 1 to 1.125 s. Deliver and verify -16 LUFS integrated with a -1.5 dBTP ceiling. Then do an incremental picture retake: replace only the end shot with a new solid RGB [70,100,130] take, retaining the original. Rebuild and verify, reporting audio measurements and reuse.";

pub fn fixture(root: &Path, mut seed: u32) -> Result<()> {
    fs::create_dir(root)?;
    for (name, n) in [("music", 96_000), ("voice", 36_000), ("hit", 12_000)] {
        let mut wav = hound::WavWriter::create(
            root.join(format!("{name}.wav")),
            hound::WavSpec {
                channels: 2,
                sample_rate: 48_000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )?;
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sign = if seed >> 31 == 0 { 1f32 } else { -1. };
            let (l, r) = match name {
                "music" => (sign * 0.08, 0.),
                "voice" => (0., 0.16 * (i as f32 * 0.05).sin() + 0.05 * sign),
                _ => (
                    0.,
                    match i {
                        480 | 483 => -0.98,
                        481 | 482 => 0.98,
                        _ => 0.,
                    },
                ),
            };
            wav.write_sample(l)?;
            wav.write_sample(r)?;
        }
        wav.finalize()?;
    }
    let p = Project::open(root)?;
    p.init(Timeline {
        canvas: [96, 64],
        ..Default::default()
    })?;
    let mut ops = Vec::new();
    for (shot, at, rgb) in [
        ("intro", [0, 24], [55, 90, 20]),
        ("end", [24, 48], [200, 120, 40]),
    ] {
        ops.push(serde_json::from_value(
            json!({"op":"take.add","shot":shot,"take":"original","media":{
            "available":[0,24],"source":{"kind":"solid","rgb":rgb}}}),
        )?);
        ops.push(serde_json::from_value(
            json!({"op":"clip.set","clip":{"id":shot,"shot":shot,"at":at}}),
        )?);
    }
    p.apply(0, "picture", ops)?;
    Ok(())
}

fn packets(root: &Path, b: &Build) -> Result<oracle::Movie> {
    oracle::inspect(&root.join("masters").join(&b.generation).join("sdr.mp4"))
}

pub fn check(root: &Path) -> Result<Value> {
    let p = Project::open(root)?;
    let t = p.snapshot()?;
    let b = p.verify(Some(t.revision))?;
    let m = &b.movies[0];
    let sound = &m.qa.decoded_sound;
    let lufs = sound.lufs.context("no integrated loudness")?;
    let peak = sound.true_peak_dbtp.context("no peak")?;
    ensure!(
        (lufs + 16.).abs() <= 0.2
            && peak <= -1.5
            && b.sound.reduction_db > 0.
            && b.sound.master_gain_db.is_some()
            && m.qa.alignment.iter().any(|a| a.lag_samples == Some(0)),
        "studio delivery: {sound:?}"
    );
    ensure!(t.mastering.loudness_lufs == Some(-16.) && t.mastering.true_peak_dbtp == Some(-1.5));
    for (role, at, gain) in [
        (Role::Dialogue, 24000, 0.),
        (Role::Music, 0, -3.),
        (Role::Sfx, 60000, -6.),
    ] {
        ensure!(
            t.stems
                .iter()
                .any(|s| s.role == role && s.at == at && s.gain_db == gain),
            "missing {role:?}"
        );
    }
    let music = t.stems.iter().find(|s| s.role == Role::Music).unwrap();
    ensure!(
        music.duck.is_some()
            && b.sound.duck_events > 0
            && (b.sound.max_duck_db - 18.).abs() < 0.01
            && music.fade_out_ms == 12,
        "duck/fade"
    );
    let pcm = p.audio_source(None)?.read(0, 96_000)?;
    let duck = 20. * (pcm[80_000] / pcm[24_000]).abs().log10();
    ensure!(
        (duck + 18.).abs() < 0.05
            && (48_000..54_000).all(|i| pcm[2 * i] == 0.)
            && pcm[2 * 54_000] != 0.
            && pcm[2 * 95_999] == 0.
            && pcm[2 * 95_998] != 0.,
        "PCM duck/fade/silence: {duck}"
    );
    let deltas = p.deltas(1, 32)?;
    let last = deltas.last().context("missing retake")?;
    let shot = &t.shots["end"];
    let selected = t.picks.get("end").context("missing new selection")?;
    ensure!(
        shot.takes.contains_key("original")
            && matches!(
                shot.takes[selected].source,
                Source::Solid {
                    rgb: [70, 100, 130]
                }
            )
            && last
                .ops
                .iter()
                .any(|o| matches!(o,Op::Pick{shot,take} if shot=="end" && take==selected))
            && last
                .ops
                .iter()
                .any(|o| matches!(o,Op::Add{shot,take,..} if shot=="end" && take==selected)),
        "expected incremental take"
    );
    let mut before = None;
    for entry in fs::read_dir(root.join("masters"))? {
        let path = entry?.path().join("proof.json");
        if path.is_file() {
            let old: Build = serde_json::from_slice(&fs::read(path)?)?;
            if old.revision + 1 == b.revision {
                before = Some(old);
            }
        }
    }
    let old = packets(root, &before.context("missing pre-retake mix build")?)?;
    let new = packets(root, &b)?;
    ensure!(
        old.video[..24] == new.video[..24]
            && old.video[24..] != new.video[24..]
            && old.audio == new.audio
            && !b.aac_encoded
            && b.remixed.is_empty()
            && m.segments
                .iter()
                .filter(|s| s.encoded)
                .map(|s| s.at)
                .eq([[24, 48]]),
        "retake locality"
    );
    Ok(
        json!({"integrated_lufs":lufs,"true_peak_dbtp":peak,"duck_events":b.sound.duck_events,
        "master_gain_db":b.sound.master_gain_db,"duck_db":duck,"lag_samples":0,"copied_gops":m.segments.iter().filter(|s|!s.encoded).count(),
        "copied_video_packets":24,"copied_aac_packets":new.audio.len()}),
    )
}

pub fn trial(root: &Path, seed: u32) -> Result<Value> {
    fixture(root, seed)?;
    let p = Project::open(root)?;
    let mut examples = ba_edit::MIX_HELP.split("--ops '").skip(1);
    for (rev, name) in [(1, "mix"), (2, "retake")] {
        let ops = examples
            .next()
            .context("missing help example")?
            .split('\'')
            .next()
            .unwrap();
        p.apply(rev, name, serde_json::from_str(ops)?)?;
        p.build(Some(rev + 1))?;
    }
    check(root)
}
