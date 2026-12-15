//! The standalone export goes through the CLI, no daemon or codec bundle.
use serde_json::{Value, json};
use std::{fs, process::Command};
#[test]
fn export_project_file_with_dissolve() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let r = Command::new(env!("CARGO_BIN_EXE_ba"))
            .current_dir(dir.path())
            .arg("edit")
            .args(args)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "{} {}",
            String::from_utf8_lossy(&r.stderr),
            String::from_utf8_lossy(&r.stdout)
        );
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    let solid = |rgb: [u8; 3]| json!({"pick":"v1","takes":{"v1":{"available":[-1,6],"source":{"kind":"solid","rgb":rgb}}}});
    let timeline = json!({"schema":"baku.edit/1","rate":[24000,1001],"canvas":[32,24],
        "shots":{"a":solid([255,0,0]),"b":solid([0,255,0])},
        "clips":[{"id":"out","shot":"a","at":[0,4]},{"id":"in","shot":"b","at":[4,8],"transition":{"kind":"dissolve","left":1,"right":1}}]});
    run(&["init", "--timeline", &timeline.to_string()]);
    let file = dir.path().join("project.json");
    let original = fs::read(&file).unwrap();
    let receipt = run(&[
        "export",
        "--project",
        "project.json",
        "--rev",
        "0",
        "--out",
        "out",
        "--format",
        "take",
    ]);
    let folder = dir.path().join("out");
    let doc: Value = serde_json::from_slice(&fs::read(folder.join("take.json")).unwrap()).unwrap();
    assert_eq!(doc["schema"], "baku.take/1");
    assert_eq!(doc["rate"], json!([24000, 1001]));
    for frame in [3, 4] {
        let name = doc["passes"]["plate"]["files"][frame].as_str().unwrap();
        assert!(name.ends_with(&format!("join-{frame}.exr")) && folder.join(name).is_file());
    }
    assert_eq!(receipt["frames"], 8);
    assert_eq!(fs::read(file).unwrap(), original);
}

#[test]
fn verified_adapter_lowers_handles_ties_repeats_and_stems() {
    let dir = tempfile::tempdir().unwrap();
    let mut wav = hound::WavWriter::create(
        dir.path().join("voice.wav"),
        hound::WavSpec {
            sample_rate: 48000,
            channels: 1,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..1000 {
        wav.write_sample(1024i16).unwrap();
    }
    wav.finalize().unwrap();
    let timeline = json!({"schema":"baku.edit/1","rate":[256,3],"canvas":[32,24],
      "shots":{"a":{"pick":"v","takes":{"v":{"available":[-2,6],"source":{"kind":"solid","rgb":[0,128,255]},
          "events":[{"id":"cue","kind":"tap","source_frame":0,"sub_frame_ppm":500000}]}}}},
      "clips":[{"id":"a","shot":"a","at":[0,1],"source_in":-1},
               {"id":"b","shot":"a","at":[1,3],"source_in":0,"ramp":[[0,0],[2,0]]}],
      "stems":[{"id":"voice","source":"voice.wav","at":12,"samples":1000}]});
    let run = |args: &[&str]| {
        let r = Command::new(env!("CARGO_BIN_EXE_ba"))
            .current_dir(dir.path())
            .env("BAKU_RUNTIME_DIR", dir.path().join("runtime"))
            .env("BAKU_GPU", "0")
            .env("XDG_CONFIG_HOME", dir.path())
            .env("APPDATA", dir.path())
            .env_remove("BAKU_EXTENSIONS")
            .env_remove("BAKU_EXTENSIONS_PROJECT")
            .args(["--session", "take-export"])
            .args(args)
            .output()
            .unwrap();
        assert!(r.status.success(), "{r:?}");
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    run(&["edit", "init", "--timeline", &timeline.to_string()]);
    run(&["edit", "export", "--out", "bundle"]);
    let script = r#"
const bm = await ba.extensions.use("baku.blood-motion");
const doc = bm.toBloodMotionEdit("bundle", {out:"edit.json"});
const take=JSON.parse(fs.read("bundle/take.json"));
take.events[0].sample_offset=480000;
try {
    bm.toBloodMotionEdit({take,sources:JSON.parse(fs.read("bundle/sources.json")),
        shots:{"shot-0":JSON.parse(fs.read("bundle/shot-0/take.json"))}});
    throw new Error("accepted excessive offset");
} catch(e) {if (!String(e).includes("event sample offset")) throw e;}
return doc;
"#;
    let doc = run(&[
        "script.run",
        "--root",
        dir.path().to_str().unwrap(),
        "--code",
        script,
    ])["result"]
        .clone();
    run(&["session.shutdown"]);
    let saved: Value =
        serde_json::from_slice(&fs::read(dir.path().join("edit.json")).unwrap()).unwrap();
    assert_eq!(doc, saved);
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["rate"], "256/3");
    assert_eq!(doc["clips"][0]["in"], 1);
    assert_eq!(doc["media"]["shot-0"]["frame_origin"], -2);
    assert_eq!(doc["media"]["shot-0"]["events"][0]["picture"], 2);
    let cut = &doc["media"]["cut-1"];
    assert_eq!(
        cut["files"],
        json!(["bundle/shot-0/0.exr", "bundle/shot-0/0.exr"])
    );
    // Baku sample 563 at frame 1; nearest-even receiver boundary is 562.
    assert_eq!(cut["events"][0]["sample_offset"], 1);
    assert_eq!(cut["events"][1]["sample_offset"], 0);
    assert_eq!(cut["events"][1]["sub_frame_ppm"], 0);
    assert_eq!(cut["events"][1]["meta"]["sub_frame_ppm"], 500000);
    assert_eq!(
        doc["clips"][2],
        json!({"id":"audio.voice","src":"audio.voice","track":10,
        "at":0,"in":0,"duration":3,"video":false,"audio":true,"audio_offset_samples":0})
    );
    assert!(
        dir.path()
            .join(doc["media"]["audio.voice"].as_str().unwrap())
            .is_file()
    );
}
