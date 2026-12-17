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
            let first = s.js(probe);
            assert_eq!(first[0], 1);
            assert_eq!(first[1], "Finish");
            assert_eq!(
                first[2],
                json!(["Non-Color", "Non-Color", "Non-Color", "sRGB"])
            );
            let digest = s.ok("session.info", json!({"digest":true}))["digest"].take();
            assert!(digest["scene"].is_string());
            s.ok("material.build", spec.clone());
            assert_eq!(digest,s.ok("session.info",json!({"digest":true}))["digest"]);
            assert_eq!(first, s.js(probe));
            // The stored recipe is not sufficient: manually changed controls
            // must be restored even though no parameter has changed.
            s.js(r#"D.materials["Finish"].node_tree.nodes["BA Roughness"].outputs[0].default_value=0.1;"#);
            s.ok("material.build",spec.clone());
            assert_eq!(s.js(r#"return D.materials["Finish"].node_tree.nodes["BA Roughness"].outputs[0].default_value;"#).as_f64(),Some(-1.));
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
