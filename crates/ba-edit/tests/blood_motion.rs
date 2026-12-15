//! Run against a Blood Motion #17 checkout with BLOOD_MOTION=/.../scripts/motion.
use anyhow::Result;
use ba_edit::{Project, mix};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn aligned_stems_and_source_events() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let root = folder.path();
    let p = Project::open(root)?;
    let mut source = hound::WavWriter::create(
        root.join("input.wav"),
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for _ in 0..52000 {
        source.write_sample(8192i16)?;
    }
    source.finalize()?;
    p.init(serde_json::from_value(json!({"schema":"baku.edit/1","canvas":[32,24],"rate":[30000,1001],
        "shots":{"hit":{"pick":"v2","takes":{"v2":{"available":[-2,5],
            "source":{"kind":"solid","rgb":[255,128,0]},
            "events":[{"id":"tap","source_frame":0,"kind":"hit","sub_frame_ppm":654321,"sample_offset":-37,
                "world_pos_mm":[100,-200,300],"uv_ppm":[0,1000000],"intensity_ppm":1000000,"tags":["impact"]}]}}}},
        "clips":[{"id":"a","at":[0,4],"shot":"hit","source_in":-1},
                 {"id":"hold","at":[4,31],"shot":"hit","source_in":0,"ramp":[[0,0],[27,0]]}],
        "stems":[{"id":"speech","source":"input.wav","role":"dialogue","at":47850,"samples":200},
                 {"id":"bed","source":"input.wav","role":"music","at":-21,"fade_in":12,"samples":51000,
                    "duck":{"key":"speech","duck_db":-12,"attack_ms":1,"release_ms":10,"hold_ms":1}}]}))?)?;
    let path = root.join("handoff/edit.json");
    assert!(p.export_blood_motion(&path, Some(1)).is_err());
    assert!(!path.exists());
    let reply = p.export_blood_motion(&path, Some(0))?;
    let doc = read(&path);
    let tree = Path::new(reply["media"].as_str().unwrap());
    let take = read(tree.join("take.json"));
    let shot = read(tree.join("shot-0/take.json"));
    assert_eq!(shot["frame_origin"], -2);
    assert_eq!(shot["events"][0]["source_frame"], 0);
    assert_eq!(doc["media"]["shot-0"]["events"][0]["picture"], 2);
    assert_eq!(doc["clips"][0]["in"], 1);
    assert_eq!(doc["clips"][1]["at"], 4);
    assert_eq!(doc["clips"][1]["duration"], 27);
    let events = take["events"].as_array().unwrap();
    assert_eq!(events.len(), 28);
    assert_eq!(events[27]["source_frame"], 30);
    assert_eq!(events[27]["sample_offset"], -37);
    assert_eq!(events[27]["world_pos_mm"], json!([100, -200, 300]));
    assert_eq!(take["rate"], json!([30000, 1001]));
    assert_eq!(doc["rate"], "30000/1001");
    let t = p.snapshot()?;
    let n = t.samples()? as usize;
    let media: BTreeMap<_, _> = t
        .stems
        .iter()
        .map(|s| (s.id.clone(), vec![0.25; 104000]))
        .collect();
    let expected = mix::mix_block(&t.stems, &media, 0, n, &mut mix::MixState::default())?;
    assert!(expected.max_duck_db > 10.);
    let mut sum = vec![0.; 2 * n];
    for (i, a) in take["audio"].as_array().unwrap().iter().enumerate() {
        let offset = a["start_offset_samples"].as_i64().unwrap();
        assert_eq!(doc["clips"][i + 2]["audio_offset_samples"], offset);
        let file = tree.join(a["path"].as_str().unwrap());
        assert_eq!(a["sha256"], ba_frames::file_hash(&file)?);
        let mut w = hound::WavReader::open(file)?;
        assert_eq!(w.spec().bits_per_sample, 24);
        assert_eq!(w.spec().sample_rate, 48000);
        assert_eq!(w.spec().channels, 2);
        assert_eq!(w.duration(), a["samples"].as_u64().unwrap() as u32);
        for (j, v) in w.samples::<i32>().enumerate() {
            let record = j as i64 - 2 * offset;
            if let Some(x) = sum.get_mut(record as usize) {
                *x += v? as f32 / 8388608.;
            }
        }
    }
    assert!(
        sum.iter()
            .zip(expected.pcm)
            .all(|(x, y)| (x - y).abs() < 0.00000025)
    );
    if let Some(bin) = std::env::var_os("BLOOD_MOTION") {
        let status = Command::new(&bin)
            .args(["project", "validate"])
            .arg(&path)
            .status()?;
        assert!(status.success());
        for (i, manifest) in [tree.join("take.json"), tree.join("shot-0/take.json")]
            .iter()
            .enumerate()
        {
            assert!(
                Command::new(&bin)
                    .args(["project", "import-take"])
                    .arg(manifest)
                    .args(["--engine", "linear", "-o"])
                    .arg(root.join(format!("read-{i}.json")))
                    .status()?
                    .success()
            );
        }
    }
    assert!(p.export_blood_motion(&path, None).is_err());
    assert_eq!(read(&path), doc);
    Ok(())
}
