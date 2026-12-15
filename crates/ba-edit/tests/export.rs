use anyhow::Result;
use ba_edit::{Project, mix};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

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
                 {"id":"bed","source":"input.wav","role":"music","at":-21,"fade_in":42,"samples":51000,"pan":-1,
                    "automation":{"gain":[{"at":0,"value":0.5},{"at":48000,"value":1.0}]},
                    "duck":{"key":"speech","duck_db":-12,"attack_ms":1,"release_ms":10,"hold_ms":1}}]}))?)?;
    let path = root.join("handoff");
    assert!(p.export_take(&path, Some(1)).is_err());
    assert!(!path.exists());
    let reply = p.export_take(&path, Some(0))?;
    let doc = read(path.join("sources.json"));
    let tree = Path::new(reply["path"].as_str().unwrap());
    let take = read(tree.join("take.json"));
    let shot = read(tree.join("shot-0/take.json"));
    assert_eq!(shot["frame_origin"], -2);
    assert_eq!(shot["events"][0]["source_frame"], 0);
    assert_eq!(doc["clips"][0]["source_in"], -1);
    assert_eq!(doc["clips"][1]["at"], json!([4, 31]));
    let plate = exr::prelude::read_first_rgba_layer_from_file(
        tree.join("shot-0/0.exr"),
        |_, _| (0., 0., 0., 0.),
        |p, _, v: (f32, f32, f32, f32)| *p = v,
    )?;
    let (r, g, b, a) = plate.layer_data.channel_data.pixels;
    assert_eq!((r, b, a), (1., 0., 1.));
    assert!((g - 0.21586).abs() < 0.0001);
    assert!(
        exr::prelude::MetaData::read_from_file(tree.join("shot-0/0.exr"), false)?.headers[0]
            .channels
            .list
            .iter()
            .all(|c| c.sample_type == exr::prelude::SampleType::F16)
    );
    let events = take["events"].as_array().unwrap();
    assert_eq!(events.len(), 28);
    assert_eq!(events[27]["source_frame"], 30);
    assert_eq!(events[27]["sample_offset"], -37);
    assert_eq!(events[27]["world_pos_mm"], json!([100, -200, 300]));
    assert_eq!(take["rate"], json!([30000, 1001]));
    assert_eq!(events[0]["sub_frame_ppm"], 654321);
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
    for a in take["audio"].as_array().unwrap() {
        let offset = a["start_offset_samples"].as_i64().unwrap();
        assert_eq!(offset, 0);
        let file = tree.join(a["path"].as_str().unwrap());
        assert_eq!(a["sha256"], ba_frames::file_hash(&file)?);
        let mut w = hound::WavReader::open(file)?;
        assert_eq!(w.spec().bits_per_sample, 24);
        assert_eq!(w.spec().sample_rate, 48000);
        assert_eq!(w.spec().channels, 2);
        assert_eq!(w.duration(), a["samples"].as_u64().unwrap() as u32);
        for (j, v) in w.samples::<i32>().enumerate() {
            // Independent closed-form reference for this fixture. The key
            // crosses the block boundary; the 1 ms hold ends at 48098.
            let t = (j / 2) as f64;
            let depth = 10_f64.powf(-12. / 20.);
            let attack = ((t - 47849.).clamp(0., 248.) / -48.).exp();
            let release = ((t - 48097.).max(0.) / -480.).exp();
            let duck = 1. - (1. - depth) * (1. - attack) * release;
            let fade = ((t + 21.) / 42.).min(1.);
            let automation = 0.5 + 0.5 * ((t + 21.) / 48000.).min(1.);
            let gain = match a["id"].as_str().unwrap() {
                "bed" if j % 2 == 0 => duck * fade * automation,
                "speech" if (47850.0..48050.0).contains(&t) => 1.,
                _ => 0.,
            };
            let v = v?;
            assert_eq!(
                v,
                (gain * 2097152.).round() as i32,
                "PCM24 sample {j} of {}",
                a["id"]
            );
            let record = j as i64 - 2 * offset;
            if let Some(x) = sum.get_mut(record as usize) {
                *x += v as f32 / 8388608.;
            }
        }
    }
    assert!(
        sum.iter()
            .zip(expected.pcm)
            .all(|(x, y)| (x - y).abs() < 0.00000025)
    );
    assert!(p.export_take(&path, None).is_err());
    assert_eq!(read(path.join("sources.json")), doc);
    Ok(())
}
