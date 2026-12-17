//! P-LINT-9: a known diagonal UV transform, data-role routing and a
//! disconnected image. A second, unused UV layer is deliberately collapsed.
#[path = "support/scene.rs"]
mod scene;

use blender_sys::shared_engine;
use scene::Scene;
use serde_json::json;
use tear_pbt::prelude::*;

#[tear_pbt::test(profile = "pr")]
fn material_preflight_tracks_the_sampled_map() {
    property(
        r#gen::tuple((
            r#gen::constant_from(vec![1., 1.5, 2., 2.5, 2.500000238418579, 8.]),
            r#gen::bool(),
            r#gen::bool(),
            r#gen::bool(),
            r#gen::bool(),
        )),
        |_, (stretch, missing, normal, srgb, exempt)| {
            shared_engine(move |engine| {
                let mut s = Scene::new(engine);
                s.ok(
                    "script.run",
                    json!({"params":{
                    "stretch":stretch,"missing":missing,"normal":normal,"srgb":srgb,"exempt":exempt
                },"code":r#"
const m=D.meshes.new("M"),o=D.objects.new("Panel",m);
C.scene.collection.objects.link(o);
m.from_pydata([[0,0,0],[1,0,0],[0,1,0]],[],[[0,1,2]]);
const base=m.uv_layers.new({name:"Unused"});
for (let i=0;i<3;i++) base.uv[i].vector=[0,0];
if (!params.missing) {
    const map=m.uv_layers.new({name:"Sampled"});
    map.uv[0].vector=[0,0]; map.uv[1].vector=[params.stretch,0]; map.uv[2].vector=[0,1];
}
m.uv_layers.active_index=0;
const mat=D.materials.new(params.exempt?"UI.Panel":"Paint"); m.materials.append(mat);
const t=mat.node_tree, bs=t.nodes.get("Principled BSDF"), uv=t.nodes.new("ShaderNodeUVMap");
uv.uv_map="Sampled";
const img=t.nodes.new("ShaderNodeTexImage"), mapping=t.nodes.new("ShaderNodeMapping");
img.image=D.images.new("Data",8,8);
img.image.colorspace_settings.name=params.srgb?"sRGB":"Non-Color";
t.links.new(uv.outputs[0],mapping.inputs["Vector"]);
t.links.new(mapping.outputs[0],img.inputs["Vector"]);
if (params.normal) {
    const n=t.nodes.new("ShaderNodeNormalMap");
    t.links.new(img.outputs[0],n.inputs["Color"]); t.links.new(n.outputs[0],bs.inputs["Normal"]);
} else t.links.new(img.outputs[0],bs.inputs["Roughness"]);
t.nodes.new("ShaderNodeTexImage").image=D.images.new("Orphan",8,8);
"#}),
                );
                let out = s.ok("scene.lint", json!({"materials":true,"fail_on":"error"}));
                assert_eq!(
                    s.js(r#"return D.objects["Panel"].data.uv_layers.active.name"#),
                    "Unused"
                );
                let rows = out["findings"].as_array().unwrap();
                let mut expected = Vec::new();
                if !exempt {
                    expected.push("unlinked_image");
                    if srgb {
                        expected.push("material_wrong_colorspace");
                        assert!(
                            rows.iter()
                                .any(|r| r["input"] == if normal { "Normal" } else { "Roughness" })
                        );
                    }
                    if missing {
                        expected.push("uv_missing");
                    } else if stretch > 1.5 {
                        expected.push("uv_anisotropy");
                        assert!(
                            rows.iter()
                                .any(|r| r["uv_map"] == "Sampled" && r["ratio"] == stretch),
                            "{out}"
                        );
                    }
                }
                let mut actual = rows
                    .iter()
                    .map(|r| r["kind"].as_str().unwrap())
                    .collect::<Vec<_>>();
                actual.sort_unstable();
                expected.sort_unstable();
                assert_eq!(actual, expected, "{out}");
                assert_eq!(
                    out["ok"],
                    exempt || !(srgb || missing || stretch > 2.5),
                    "{out}"
                );
            });
        },
    )
    .example((2.5, false, true, false, false))
    .example((2.500000238418579, false, false, true, false))
    .example((8., true, true, true, true))
    .suppress_health_check(HealthCheck::TooSlow)
    .property_id("P-LINT-9")
    .seed(0xBA_11_09)
    .runs(32)
    .check();
}
