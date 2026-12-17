//! P-MATERIAL-VARIANTS: tile pixels depend on the row, never its predecessors.
#[allow(dead_code)]
#[path = "support/scene.rs"]
mod scene;

use blender_sys::shared_engine;
use scene::Scene;
use serde_json::{Value, json};
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn reversing_the_sheet_only_reverses_the_tiles() {
    property(
        r#gen::tuple((
            r#gen::u8_range(1..=9),
            r#gen::u8_range(0..=100),
            r#gen::bool(),
        )),
        |_, (count, percent, warmup)| {
            shared_engine(move |engine| check_order(engine, count, percent, warmup));
        },
    )
    .suppress_health_check(HealthCheck::TooSlow)
    .property_id("P-MATERIAL-VARIANTS")
    .runs(12)
    .seed(0xBA_6D_01)
    .check();
}

fn check_order(engine: &blender_sys::BlenderEngine, count: u8, percent: u8, warmup: bool) {
    let mut scene = Scene::new(engine);
    engine
        .op_call_json("MESH_OT_primitive_cube_add", "{}", None)
        .unwrap();
    engine
        .op_call_json("OBJECT_OT_camera_add", r#"{"location":[0,0,6]}"#, None)
        .unwrap();
    engine
        .op_call_json(
            "OBJECT_OT_light_add",
            r#"{"type":"SUN","rotation":[0.45,0,0]}"#,
            None,
        )
        .unwrap();
    engine
        .rna_set_any_json("scene.camera", r#""Camera""#)
        .unwrap();
    engine
        .rna_set_any_json("scene.render.engine", r#""CYCLES""#)
        .unwrap();
    engine
        .rna_set_any_json("scene.cycles.use_denoising", "false")
        .unwrap();
    engine.scene_set_frame(i32::from(percent) + 1).unwrap();
    scene.ok(
        "material.build",
        json!({"name":"Paint","object":"Cube","roughness":0.37}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheet.png");
    let amount = f64::from(percent) / 100.;
    let mut variants: Vec<_> = (0..count)
        .map(|i| {
            let overrides = match i % 4 {
                0 => json!({"tint":[1,amount,0],"metallic":amount}),
                1 => json!({}),
                2 => json!({"preset":"matte","tint":[0,amount,1],"roughness":amount}),
                _ => json!({"scale":amount+0.1,"grime":amount,"wear":1.-amount,"wetness":amount}),
            };
            json!({"label":format!("Tile {i}"),"material":"Paint","overrides":overrides})
        })
        .collect();
    let before = scene.ok("session.info", json!({"digest":true}))["digest"].take();
    assert!(before["scene"].is_string());
    let mut render = |rows: &[Value], warm: bool| {
        let out = scene.ok(
            "render.contact_sheet",
            json!({
                "variants":rows,"cols":count,"warmup":warm,"path":path,
                "gutter":0,"label_position":"none","tile_width":16,"tile_height":16,
            }),
        );
        assert_eq!(out["source"], "views");
        let sidecar: Value =
            serde_json::from_slice(&std::fs::read(out["cells"].as_str().unwrap()).unwrap())
                .unwrap();
        let mut image = image::open(&path).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (16 * u32::from(count), 16));
        assert_eq!(
            scene.ok("session.info", json!({"digest":true}))["digest"],
            before
        );
        rows.iter()
            .enumerate()
            .map(|(i, row)| {
                assert_eq!(sidecar["cells"][i]["label"], row["label"]);
                assert_eq!(sidecar["cells"][i]["frame"], u32::from(percent) + 1);
                image::imageops::crop(&mut image, i as u32 * 16, 0, 16, 16).to_image()
            })
            .collect::<Vec<_>>()
    };
    let mut original = render(&variants, warmup);
    variants.reverse();
    original.reverse();
    assert_eq!(render(&variants, !warmup), original);
    let failure = scene
        .call(
            "render.contact_sheet",
            json!({
                "variants":variants,"preset":"workbench","path":path,
                "tile_width":16,"tile_height":16,
            }),
        )
        .unwrap_err();
    assert_eq!(failure.code, ba_protocol::ErrorCode::InvalidState);
    assert_eq!(
        scene.ok("session.info", json!({"digest":true}))["digest"],
        before
    );
}
