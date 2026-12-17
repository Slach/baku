//! GPU-free Cycles renders on the author, so leaks cannot hide in a disposable worker.
use super::*;
use crate::{HandlerRegistry, SessionState};
use ba_protocol::{BaConfig, GpuMode};
use ba_spec::SpecRegistry;

#[test]
fn evaluated_shader_is_restored_after_success_and_interrupted_render() {
    blender_sys::shared_engine(|eng| -> Result<(), String> {
        eng.file_reset(32, 32, 1, 24).unwrap();
        eng.op_call_json("MESH_OT_primitive_cube_add", "{}", None)
            .unwrap();
        let _handles = Handles::acquire()?;
        let data = R::data()?;
        let mat = data.ptr("materials")?.make("new", &[Arg::Str("Finish")])?;
        mat.set_bool("use_nodes", true)?;
        let cube = data.ptr("meshes")?.named("Cube")?.unwrap();
        cube.ptr("materials")?.exec("append", &[Arg::Ptr(mat)])?;
        blender_sys::rna::sync(false);

        // Fetch the graph only once. evaluated_depsgraph_get after rendering
        // would flush pending changes itself and mask a stale evaluated ID.
        let graph = R::context()?.call("evaluated_depsgraph_get", &[])?;
        let roughness = || -> Result<f32, String> {
            let evaluated = mat.call("evaluated_get", &[graph])?;
            assert!(evaluated.boolean("is_evaluated")?);
            let nodes = evaluated.ptr("node_tree")?.ptr("nodes")?;
            let bsdf = nodes.named("Principled BSDF")?.unwrap();
            shader::input(bsdf, "Roughness")
                .unwrap()
                .num("default_value")
        };
        let original = roughness()?;
        let sheet = Sheet::prepare(&json!({"variants":[
            {"label":"Gloss","material":"Finish","overrides":{"roughness":0.125}},
            {"label":"Matte","material":"Finish","overrides":{"roughness":0.875}}
        ]}))
        .unwrap()
        .unwrap();
        for interrupt in [false, true] {
            let result = sheet.render(eng, |i| {
                // Model the renderer evaluating the shader before it succeeds
                // or fails, without relying on a particular backend's caches.
                eng.depsgraph_update().unwrap();
                assert_eq!(roughness().unwrap(), [0.125, 0.875][i]);
                if interrupt && i == 1 {
                    return Err(failed("interrupted".into()));
                }
                Ok(())
            });
            assert_eq!(result.is_err(), interrupt);
            assert_eq!(roughness()?, original);
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn labelled_tiles_restore_the_original_even_when_the_renderer_fails() {
    blender_sys::shared_engine(|eng| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("variants.png");
        let handlers = HandlerRegistry::new();
        let specs = SpecRegistry::load_all();
        let mut state = SessionState::new("sheet-variants");
        let mut config = BaConfig {
            gpu: GpuMode::Off,
            cycles_device: "CPU".into(),
            ..Default::default()
        };
        let mut call = |cmd: &str, p: Value| {
            let original = (state.mirror.revision(), state.dirty);
            let out = handlers.dispatch(cmd, &p, eng, &mut state, &mut config, &specs);
            if cmd == "render.contact_sheet" {
                assert_eq!(original, (state.mirror.revision(), state.dirty));
                if let Ok(result) = &out {
                    let errors =
                        ba_spec::validate_params(result, &specs.get(cmd).unwrap().result_schema);
                    assert!(errors.is_empty(), "{errors:?}");
                }
            }
            out
        };
        call("session.reset", json!({"width":32,"height":32,"samples":1})).unwrap();
        eng.op_call_json("MESH_OT_primitive_cube_add", "{}", None)
            .unwrap();
        eng.op_call_json("OBJECT_OT_camera_add", r#"{"location":[0,0,6]}"#, None)
            .unwrap();
        eng.op_call_json(
            "OBJECT_OT_light_add",
            r#"{"type":"SUN","rotation":[0.45,0,0]}"#,
            None,
        )
        .unwrap();
        eng.rna_set_any_json("scene.camera", r#""Camera""#).unwrap();
        eng.rna_set_any_json("scene.render.engine", r#""CYCLES""#)
            .unwrap();
        eng.rna_set_any_json("scene.cycles.use_denoising", "false")
            .unwrap();
        eng.scene_set_frame(7).unwrap();
        // A scalar override on a textured channel must restore its -1
        // sentinel exactly, keeping the packed image connected.
        let roughness = dir.path().join("roughness.png");
        image::RgbImage::from_pixel(4, 4, image::Rgb([186; 3]))
            .save(&roughness)
            .unwrap();
        call(
            "material.build",
            json!({"name":"Paint","object":"Cube","images":{"roughness":roughness}}),
        )
        .unwrap();
        let fingerprint = json!({"digest":true,"producer":true});
        let before = call("session.info", fingerprint.clone()).unwrap();
        assert!(before["digest"]["scene"].is_string());
        let variants = json!([
            {"label":"Red","material":"Paint","overrides":{"tint":[1,0,0],"preset":"metal","metallic":0,"roughness":0.8}},
            {"label":"Original","material":"Paint","overrides":{}},
            {"label":"Green","material":"Paint","overrides":{"color":[0,1,0,1]}},
            {"label":"Used","material":"Paint","overrides":{"scale":2,"wear":0.7,"grime":0.5,"dust":0.3,"wetness":1}}
        ]);
        let mut params = json!({"variants":variants,"path":path,"tile_width":32,"tile_height":32,
            "warmup":true,"detail":true});
        let out = call("render.contact_sheet", params.clone()).unwrap();
        assert_eq!(out["source"], "views");
        assert_eq!(out["frames"], json!([7, 7, 7, 7]));
        assert_eq!(out["labels"], json!(["Red", "Original", "Green", "Used"]));
        assert_eq!(out["planned_frames"], 4);
        assert_eq!(out["anim_frames_rendered"], 4);
        let sidecar: Value =
            serde_json::from_slice(&std::fs::read(out["cells"].as_str().unwrap()).unwrap())
                .unwrap();
        let img = image::open(path).unwrap().to_rgb8();
        let centre = |i: usize| {
            let cell = &sidecar["cells"][i];
            assert_eq!(cell["label"], out["labels"][i]);
            assert_eq!(cell["frame"], 7);
            let axis = |j: usize| cell["rect"][j].as_u64().unwrap() as u32 + 16;
            img.get_pixel(axis(0), axis(1)).0
        };
        let red = centre(0);
        let white = centre(1);
        let green = centre(2);
        assert!(red[0] > red[1].saturating_add(20), "{red:?}");
        assert!(green[1] > green[0].saturating_add(20), "{green:?}");
        assert!(
            white[0] > 20 && white[0].abs_diff(white[1]) < 5,
            "{white:?}"
        );
        let check = |after: Value| {
            for field in ["digest", "producer", "dirty"] {
                assert_eq!(before[field], after[field], "changed {field}");
            }
        };
        check(call("session.info", fingerprint.clone()).unwrap());
        // The first tile's sockets have been changed before workbench fails on this CPU actor.
        params["preset"] = json!("workbench");
        let err = call("render.contact_sheet", params.clone()).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidState, "{err:?}");
        check(call("session.info", fingerprint.clone()).unwrap());
        params["variants"][3]["material"] = json!("Missing");
        let err = call("render.contact_sheet", params).unwrap_err();
        assert!(err.message.contains("variants[3]"), "{err:?}");
        check(call("session.info", fingerprint).unwrap());
    });
}

#[test]
fn variants_are_bounded_and_cannot_be_mixed_with_other_sources() {
    let valid = json!({"label":"A","material":"M","overrides":{"preset":"matte"}});
    let specs = SpecRegistry::load_all();
    let schema = &specs.get("render.contact_sheet").unwrap().params_schema;
    for n in [0, 1, 9, 10] {
        let params = json!({"variants":vec![valid.clone();n]});
        assert_eq!(
            ba_spec::validate_params(&params, schema).is_empty(),
            (1..=9).contains(&n)
        );
    }
    for overrides in [
        json!({"scale":0}),
        json!({"tint":[1,2]}),
        json!({"roughness":1.1}),
        json!({"wetnes":0}),
    ] {
        let mut row = valid.clone();
        row["overrides"] = overrides;
        assert!(!ba_spec::validate_params(&json!({"variants":[row]}), schema).is_empty());
    }
    for key in [
        "images", "views", "targets", "frames", "count", "shots", "labels",
    ] {
        let mut p = json!({"variants":[valid]});
        p[key] = json!(true);
        assert!(Sheet::prepare(&p).is_err(), "{key}");
    }
}
