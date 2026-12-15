//! BM-1: top-left crops vs an independent pixel-grid oracle. BM-2:
// after a fractional-rate cut a delay is a negative source seek, not a
// rounded video in-point. Read the exported WAV at the receiver's offset.
use ba_commands::handlers::render::window::render_window;
use ba_edit::Project;
use serde_json::{Value, json};
use std::{fs, path::Path};
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn crop_places_exact_border() {
    property(
        r#gen::tuple((
            r#gen::u8_range(0..=127),
            r#gen::u8_range(0..=127),
            r#gen::u8_range(128..=255),
            r#gen::u8_range(128..=255),
        )),
        |_, (l, b, r, t)| {
            let actual =
                render_window([768, 512], [l, b, r, t].map(|n| f32::from(n) / 256.)).unwrap();
            let [x, y, w, h] = actual;
            assert_eq!(
                [x, 512 - y - h, x + w, 512 - y],
                [
                    3 * u32::from(l),
                    2 * u32::from(b),
                    3 * u32::from(r),
                    2 * u32::from(t)
                ]
            );
        },
    )
    .property_id("P-BM-1")
    .seed(0xb100d)
    .check();
}

fn read(p: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

#[tear_pbt::test(profile = "pr")]
fn sample_alignment() {
    property(r#gen::tuple((r#gen::constant_from(vec![24000,30000,60000]), r#gen::i32_range(-300..=300),
        r#gen::i32_range(1..=8))),|_,(num,at,cut)|{
        let dir=tempfile::tempdir().unwrap();
        let p=Project::open(dir.path()).unwrap();
        let mut wav=hound::WavWriter::create(dir.path().join("cue.wav"),hound::WavSpec{channels:1,bits_per_sample:16,sample_format:hound::SampleFormat::Int,sample_rate:48000}).unwrap();
        for i in 0..2000 {wav.write_sample(if i==500 {8192i16}else{0}).unwrap();}
        wav.finalize().unwrap();
        p.init(serde_json::from_value(json!({"schema":"baku.edit/1","rate":[num,1001],"canvas":[16,16],
            "shots":{"s":{"pick":"a","takes":{"a":{"available":[-2,8],"source":{"kind":"solid","rgb":[5,23,128]},
            "events":[{"id":"cue","kind":"contact","source_frame":-2,"sample_offset":at}]}}}},
            "clips":[{"id":"lead","shot":"s","at":[0,cut],"source_in":0},{"id":"tail","shot":"s","at":[cut,cut+2],"source_in":-2}],
            "stems":[{"id":"sound","source":"cue.wav","at":at}]})).unwrap()).unwrap();
        let out=dir.path().join("edit.json");
        let receipt=p.export_blood_motion(&out,Some(0)).unwrap();
        let take=read(receipt["take"].as_str().unwrap());
        let doc=read(out);
        assert_eq!(doc["rate"],format!("{num}/1001"));
        assert_eq!(doc["clips"][0]["in"],2);
        assert_eq!(doc["clips"][1]["at"],cut);
        assert_eq!(take["events"][0]["source_frame"],cut);
        assert_eq!(take["events"][0]["sample_offset"],at);
        let audio=&take["audio"][0];
        assert_eq!(audio["start_offset_samples"],-at);
        assert_eq!(doc["clips"][2]["audio_offset_samples"],-at);
        let mut w=hound::WavReader::open(dir.path().join(doc["media"]["audio.sound"].as_str().unwrap())).unwrap();
        assert_eq!(w.spec().bits_per_sample,24);
        assert_eq!(w.spec().sample_rate,48000);
        assert_eq!(w.spec().channels,2);
        assert_eq!(audio["samples"],w.duration());
        assert!((i64::from(w.duration())+i64::from(at))*i64::from(num)>=i64::from(cut+2)*1001*48000);
        let impulse=w.samples::<i32>().position(|v|v.unwrap()!=0).unwrap()/2;
        assert_eq!(impulse as i32-audio["start_offset_samples"].as_i64().unwrap() as i32,500+at);
    }).property_id("P-BM-2").seed(0xa0d10).runs(24).check();
}
