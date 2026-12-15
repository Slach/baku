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
        "--blood-motion",
        "out/edit.json",
    ]);
    let doc: Value =
        serde_json::from_slice(&fs::read(dir.path().join("out/edit.json")).unwrap()).unwrap();
    assert_eq!(doc["rate"], "24000/1001");
    assert_eq!(doc["clips"][1]["at"], 4);
    assert_eq!(doc["clips"][0]["duration"], 4);
    let folder = dir.path().join("out");
    for (clip, picture, frame) in [(0, 3, 3), (1, 0, 4)] {
        let src = doc["clips"][clip]["src"].as_str().unwrap();
        let name = doc["media"][src]["files"][picture].as_str().unwrap();
        assert!(name.ends_with(&format!("join-{frame}.exr")) && folder.join(name).is_file());
    }
    assert_eq!(receipt["frames"], 8);
    assert_eq!(fs::read(file).unwrap(), original);
}
