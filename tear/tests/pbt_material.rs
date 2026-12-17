//! Material contracts at the serialized image and Blender RNA boundaries.
#[path = "support/scene.rs"]
mod scene;

use ba_material_gpu::{PRESETS, generate};
use blender_sys::shared_engine;
use scene::Scene;
use serde_json::json;
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn image_roles_survive_repeated_assignments() {
    property(r#gen::u8_range(0..=255), |_, value| {
        shared_engine(move |engine| {
            let mut s = Scene::new(engine);
            s.js(r#"
                const me=D.meshes.new("Panel");
                me.from_pydata([[0,0,0],[1,0,0],[0,1,0]],[],[[0,1,2]]);
                C.scene.collection.objects.link(D.objects.new("Panel",me));
                const uvs=me.uv_layers.new({name:"Surface"}).uv;
                uvs[0].vector=[0,0]; uvs[1].vector=[1,0]; uvs[2].vector=[0,1];
            "#);
            let dir = tempfile::tempdir().unwrap();
            let mut maps = json!({});
            for (role, rgb) in [
                ("albedo", [value, 120, 90]),
                ("normal", [128, 128, 255]),
                ("roughness", [value; 3]),
                ("metallic", [255 - value; 3]),
            ] {
                let path = dir.path().join(format!("{role}.png"));
                image::RgbImage::from_pixel(4, 4, image::Rgb(rgb))
                    .save(&path)
                    .unwrap();
                maps[role] = json!(path);
            }
            let spec = json!({"object":"Panel","name":"Finish","projection":"uv","images":maps});
            let probe = r#"
                const slots=D.objects["Panel"].data.materials;
                const m=slots[0], tree=m.node_tree, roles=[];
                for (const n of tree.nodes) {
                    if (n.type==="TEX_IMAGE") {
                        if (!n.image.packed_file) throw Error("external dependency");
                        roles.push(n.image.colorspace_settings.name);
                    }
                }
                return [slots.length, m.name, roles.sort(), tree.nodes.length, tree.links.length,
                        D.materials.length, D.images.length];
            "#;
            s.ok("material.build", spec.clone());
            assert!(s.state.eval_pending.is_some());
            let first = s.js(probe);
            assert!(s.state.eval_pending.is_none());
            assert_eq!(first[0], 1);
            assert_eq!(first[1], "Finish");
            assert_eq!(
                first[2],
                json!(["Non-Color", "Non-Color", "Non-Color", "sRGB"])
            );
            let digest = s.ok("session.info", json!({"digest":true}))["digest"].take();
            assert!(digest["scene"].is_string());
            let mut equivalent = spec.clone();
            equivalent["resolution"] = json!(1024);
            s.ok("material.build", equivalent);
            assert_eq!(digest,s.ok("session.info",json!({"digest":true}))["digest"]);
            assert_eq!(first, s.js(probe));
            // Manually changed controls and image settings
            // must be restored even though no parameter has changed.
            s.js(r#"D.materials["Finish"].node_tree.nodes["BA Roughness"].outputs[0].default_value=0.1;"#);
            s.ok("material.build",spec.clone());
            assert_eq!(s.js(r#"return D.materials["Finish"].node_tree.nodes["BA Roughness"].outputs[0].default_value;"#).as_f64(),Some(-1.));
            s.js(r#"const n=D.materials["Finish"].node_tree.nodes;
                n["BA Albedo Map"].projection="BOX";
                n["BA OpenGL Normal"].inputs["Strength"].default_value=0;
                n["Principled BSDF"].inputs["Alpha"].default_value=0;"#);
            s.ok("material.build",spec.clone());
            assert_eq!(s.js(r#"const n=D.materials["Finish"].node_tree.nodes;
                return [n["BA Albedo Map"].projection,n["BA OpenGL Normal"].inputs["Strength"].default_value,
                    n["Principled BSDF"].inputs["Alpha"].default_value];"#),json!(["FLAT",1,1]));
            let mut bad = spec;
            bad["images"]["normal"] = json!(dir.path().join("absent.png"));
            assert!(s.call("material.build", bad).is_err());
            assert_eq!(first, s.js(probe));
        });
    })
    .property_id("P-MATERIAL-1")
    .seed(0xa81e)
    .runs(12)
    .check();
}

#[tear_pbt::test(profile = "pr")]
fn budget_is_enforced_before_gpu_allocation() {
    property(r#gen::u32_range(4097..=u32::MAX), |_, size| {
        prop_assert!(generate("concrete", size, 1).is_err());
    })
    .example(u32::MAX)
    .property_id("P-MATERIAL-2")
    .seed(0xa81f)
    .check();
}

#[tear_pbt::test(profile = "pr")]
fn periodic_packed_channels() {
    // Explicit opt-in: this lane requires real hardware and must fail if it is unavailable.
    if std::env::var("BA_TEAR_GPU").as_deref() != Ok("1") {
        return;
    }
    let last = (PRESETS.len() - 1) as u32;
    let mut cases = property(
        r#gen::tuple((r#gen::u32_range(0..=last), r#gen::u32_range(0..=u32::MAX))),
        |_, (index, seed)| {
            let preset = PRESETS[index as usize];
            let a = generate(preset, 1024, seed).unwrap();
            let b = generate(preset, 1024, seed).unwrap();
            let mut hash = blake3::Hasher::new();
            for (role, bytes, repeat) in [
                ("albedo", a.albedo, b.albedo),
                ("normal", a.normal, b.normal),
                ("height", a.height, b.height),
                ("roughness", a.roughness, b.roughness),
                ("metallic", a.metallic, b.metallic),
            ] {
                assert!(bytes == repeat, "{preset}/{role} not repeatable");
                let img = image::load_from_memory(&bytes).unwrap().into_rgb8();
                assert_eq!(img.dimensions(), (1024, 1024));
                hash.update(img.as_raw());
                for i in 0..1024 {
                    assert_eq!(
                        img[(0, i)],
                        img[(1023, i)],
                        "{preset}/{role} horizontal seam"
                    );
                    assert_eq!(img[(i, 0)], img[(i, 1023)], "{preset}/{role} vertical seam");
                }
                if role == "normal" {
                    for p in img.pixels() {
                        let [x, y, z] = p.0.map(|v| f32::from(v) / 127.5 - 1.);
                        assert!(
                            z >= 0. && (x * x + y * y + z * z - 1.).abs() < 0.015,
                            "{preset}: {p:?}"
                        );
                    }
                }
                if role == "albedo" {
                    assert!(
                        img.pixels().any(|p| p != &img[(0, 0)]),
                        "{preset} flat albedo"
                    );
                }
            }
            eprintln!("P-MATERIAL-3 {seed} {preset} {}", hash.finalize());
        },
    );
    for index in 0..=last {
        cases = cases.example((index, 0)).example((index, u32::MAX));
    }
    cases
        .property_id("P-MATERIAL-3")
        .seed(0xa820)
        .runs(36)
        .check();
}

#[test]
fn projection_uses_scene_metres_and_ignores_disabled_units() {
    shared_engine(|engine| {
        let mut s = Scene::new(engine);
        s.js(r#"
            C.scene.unit_settings.scale_length=0.01;
            C.scene.unit_settings.system="NONE";
        "#);
        let spec = json!({"name":"Scale","scale":2.});
        let probe = r#"
            const nodes=D.materials["Scale"].node_tree.nodes;
            const frequency=nodes["BA World Scale"].inputs["Scale"].links[0].from_node;
            return [frequency.inputs[0].default_value,frequency.inputs[1].links[0].from_node.outputs[0].default_value];
        "#;
        s.ok("material.build", spec.clone());
        assert_eq!(s.js(probe), json!([1, 2]));
        s.js(r#"C.scene.unit_settings.system="METRIC"; C.scene.unit_settings.scale_length=0.01;"#);
        s.ok("material.build", spec);
        let inputs = s.js(probe);
        assert!((inputs[0].as_f64().unwrap() - 0.01).abs() < 1e-6);
        assert_eq!(inputs[1], 2);
    });
}

#[tear_pbt::test(profile = "pr")]
fn batch_reapply_and_late_failure_preserve_scene() {
    property(r#gen::u8_range(0..=255), |_, value| {
        shared_engine(move |engine| {
            let mut s = Scene::new(engine);
            s.js(r#"
                for(const name of ["Left","Right"]){
                    await bpy.ops.mesh.primitive_cube_add();
                    C.active_object.name=name;
                }
            "#);
            let v = f64::from(value)/255.;
            let batch = json!({"materials":[
                {"name":"A","object":"Left","color":[v,0,0],"coat":v},
                {"name":"B","object":"Right","roughness":1.-v}
            ]});
            let first = s.ok("material.build",batch.clone());
            let digest = s.ok("session.info",json!({"digest":true}))["digest"].take();
            assert_eq!(first,s.ok("material.build",batch.clone()));
            let probe = r#"return [D.materials.length,D.images.length,...["Left","Right"].map(n=>D.objects[n].active_material.name)]"#;
            let before = s.js(probe);
            assert_eq!(before[2],"A");
            assert_eq!(before[3],"B");
            assert_eq!(digest,s.ok("session.info",json!({"digest":true}))["digest"]);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("gray.png");
            image::RgbImage::from_pixel(3,3,image::Rgb([value;3])).save(&path).unwrap();
            for bad in [
                json!({"name":"Missing","object":"Absent"}),
                json!({"name":"A"}),
                json!({"name":"é".repeat(128)}),
                json!({"name":"Conflict","object":"Left"}),
                json!({"name":"EmptyAtlas","layers":[{"mask":"ao","strength":1,"coat":1}]}),
                json!({"name":"MissingMap","images":{"albedo":dir.path().join("absent.png")}}),
            ] {
                let spec = json!({"materials":[{"name":"A","object":"Left","metallic":1,"images":{"height":path}},bad]});
                assert!(s.call("material.build",spec).is_err());
                assert_eq!(before,s.js(probe));
                assert_eq!(digest,s.ok("session.info",json!({"digest":true}))["digest"]);
            }
        });
    }).property_id("P-MATERIAL-4").seed(0xa821).runs(12).check();
}

#[test]
fn paired_presets_share_packed_planes_and_keep_lint_clean() {
    if std::env::var("BA_TEAR_GPU").as_deref() != Ok("1") {
        return;
    }
    shared_engine(|engine| {
        let mut s = Scene::new(engine);
        s.js(r#"
            for (const name of ["Wall","Frame","Trim"]) {
                await bpy.ops.mesh.primitive_cube_add();
                C.active_object.name=name;
                C.active_object.data.materials.append(D.materials.new(name));
            }
        "#);
        for cmd in ["scene.inspect", "session.info"] {
            let flat = s.ok(cmd, json!({}));
            assert_eq!(flat["flat_materials"].as_array().unwrap().len(), 3);
            assert!(
                flat["next_step"]
                    .as_str()
                    .unwrap()
                    .contains("material.build")
            );
        }
        let params = json!({"lint":true,"materials":[
            {"name":"Wall","preset":"brick","jointless":true,"resolution":1024},
            {"name":"Frame","preset":"metal_painted","pigment":[0.2,0.1,0.05],"resolution":1024},
            {"name":"Trim","preset":"metal_painted","pigment":[0.1,0.3,0.4],"resolution":1024}
        ]});
        let first = s.ok("material.build", params.clone());
        assert_eq!(first["lint"]["findings"], json!([]), "{first}");
        assert_eq!(
            first["materials"][1]["images"],
            first["materials"][2]["images"]
        );
        let info = s.ok("session.info", json!({"digest":true}));
        assert!(info.get("next_step").is_none());
        assert_eq!(first, s.ok("material.build", params));
        assert_eq!(
            info["digest"],
            s.ok("session.info", json!({"digest":true}))["digest"]
        );
    });
}

#[test]
fn surface_discovery_and_non_node_data_are_safe_without_a_gpu() {
    shared_engine(|engine| {
        let mut s = Scene::new(engine);
        s.js(r#"
            await bpy.ops.mesh.primitive_cube_add();
            const plain=D.materials.new("Panel"), ink=D.materials.new("Ink");
            D.materials.create_gpencil_data(ink);
            const slots=C.active_object.data.materials;
            slots.append(plain);slots.append(ink);
            // 5.3 deprecates this setter and always reads true. Audit the
            // actual pre-call value rather than assuming Blender changed it.
            plain.use_nodes=false;
        "#);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("discovery.blend");
        s.ok("session.save", json!({"path":path}));
        for (cmd, args) in [
            ("session.open", json!({"path":path})),
            ("session.open", json!({"path":path,"run_scripts":true})),
            ("session.info", json!({})),
            ("scene.inspect", json!({})),
            ("scene.inspect", json!({"detail":true})),
        ] {
            let out = s.ok(cmd, args);
            assert_eq!(out["flat_materials"], json!(["Panel"]), "{cmd}");
            assert!(
                out["next_step"]
                    .as_str()
                    .unwrap()
                    .contains("material.build")
            );
        }
        let probe = r#"return [...D.materials].map(m=>[m.name,m.use_nodes,m.is_grease_pencil,m.node_tree?.nodes.length])"#;
        let before = s.js(probe);
        let err = s
            .call(
                "material.build",
                json!({"materials":[{"name":"Panel","metallic":1},{"name":"Ink"}]}),
            )
            .unwrap_err();
        assert_eq!(err.code, ba_protocol::ErrorCode::ValidationError);
        assert!(err.message.contains("params.materials[1]"));
        assert_eq!(before, s.js(probe));
        let spec = json!({"name":"Panel","pigment":[0.25,0.5,0.75]});
        s.ok("material.build", spec.clone());
        s.js(r#"D.materials["Panel"].node_tree.nodes["Principled BSDF"].inputs["Sheen Weight"].default_value=0.7"#);
        s.ok("material.build", spec);
        assert_eq!(s.js(r#"
            const nt=D.materials["Panel"].node_tree;
            const bs=nt.nodes["Principled BSDF"], col=nt.nodes["BA Color"];
            const seen=new Set();
            function visit(n){
                if(seen.has(n.name))return;
                seen.add(n.name);
                for(const input of n.inputs) for(const link of input.links)visit(link.from_node);
            }
            visit(bs.inputs["Base Color"].links[0].from_node);
            return [bs.inputs["Sheen Weight"].default_value,seen.has(col.name),[...col.outputs[0].default_value]];
        "#),json!([0,true,[0.25,0.5,0.75,1]]));
        assert!(s.ok("session.info", json!({})).get("next_step").is_none());
    });
}
