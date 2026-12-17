//! Exercise public dispatch, evaluated material slots and real image metadata.
use crate::{HandlerRegistry, SessionState};
use ba_protocol::{BaConfig, GpuMode};
use ba_spec::SpecRegistry;
use serde_json::{Value, json};
use std::time::Instant;

fn scene(test: impl FnOnce(&mut dyn FnMut(&str, Value) -> Value) + Send + 'static) {
    blender_sys::shared_engine(move |engine| {
        let handlers = HandlerRegistry::new();
        let specs = SpecRegistry::load_all();
        let mut state = SessionState::new("material-lint");
        let mut cfg = BaConfig {
            gpu: GpuMode::Off,
            ..Default::default()
        };
        let mut call = |cmd: &str, args: Value| {
            handlers
                .dispatch(cmd, &args, engine, &mut state, &mut cfg, &specs)
                .unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
        };
        call("session.reset", json!({"width":64,"height":64}));
        test(&mut call);
    });
}

const SETUP: &str = r#"
function make(name,matName=name) {
    const me=D.meshes.new(name);
    me.from_pydata([[0,0,0],[1,0,0],[0,1,0]],[],[[0,1,2]]);
    const ob=D.objects.new(name,me); C.scene.collection.objects.link(ob);
    ob.location.x=D.objects.length*5;
    const mat=D.materials.new(matName); me.materials.append(mat);
    const nt=mat.node_tree, bs=nt.nodes.get("Principled BSDF");
    return {ob,me,nt,bs};
}
function uv(me,k=1) {
    const map=me.uv_layers.new({name:"Surface"});
    map.uv[0].vector=[0,0]; map.uv[1].vector=[k,0]; map.uv[2].vector=[0,1];
}
function image(nt,name,space="sRGB") {
    const i=nt.nodes.new("ShaderNodeTexImage");
    i.image=D.images.new(name,8,8); i.image.colorspace_settings.name=space; return i;
}
"#;

fn kinds(out: &Value) -> Vec<&str> {
    let mut kinds = out["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            assert!(
                r["material"].is_string() && r["fix_hint"].is_string(),
                "{r}"
            );
            r["kind"].as_str().unwrap()
        })
        .collect::<Vec<_>>();
    kinds.sort_unstable();
    kinds
}

#[test]
fn material_lint_active_maps_and_policy() {
    scene(|call| {
        call(
            "script.run",
            json!({"code":SETUP.to_owned()+r#"
const {nt,bs,me}=make("Panel","Paint"); uv(me,4);
const normal=nt.nodes.new("ShaderNodeNormalMap"), split=nt.nodes.new("ShaderNodeSeparateColor");
nt.links.new(image(nt,"N").outputs["Color"],normal.inputs["Color"]);
nt.links.new(normal.outputs[0],bs.inputs["Normal"]);
nt.links.new(image(nt,"ORM").outputs["Color"],split.inputs["Color"]);
nt.links.new(split.outputs[1],bs.inputs["Roughness"]);
const missing=nt.nodes.new("ShaderNodeTexImage");
nt.links.new(missing.outputs[0],bs.inputs["Base Color"]);
image(nt,"Disconnected");
const bad=make("MissingUV"); const i=image(bad.nt,"Diffuse");
bad.nt.links.new(i.outputs["Color"],bad.bs.inputs["Base Color"]);
const unused=make("Unused"); unused.ob.hide_render=true;
me.materials.append(unused.me.materials[0]);
unused.bs.inputs["Base Color"].default_value=[1,1,1,1];
"#}),
        );
        let args = json!({"materials":true,"fail_on":"error"});
        let out = call("scene.lint", args.clone());
        assert_eq!(
            kinds(&out),
            [
                "material_wrong_colorspace",
                "material_wrong_colorspace",
                "missing_image",
                "unlinked_image",
                "uv_anisotropy",
                "uv_missing"
            ],
            "{out}"
        );
        assert_eq!(out["errors"], 5);
        assert_eq!(out["ok"], false);
        let rows = out["findings"].as_array().unwrap();
        for input in ["Normal", "Roughness"] {
            assert!(rows.iter().any(|r| r["input"] == input
                && r["material"] == "Paint"
                && r["colorspace"] == "sRGB"));
        }
        assert!(
            rows.iter()
                .any(|r| r["material"] == "MissingUV" && r["kind"] == "uv_missing")
        );
        assert!(
            rows.iter()
                .any(|r| r["ratio"] == 4.0 && r["material"] == "Paint")
        );
        let plain = call("scene.lint", json!({}));
        assert_eq!(plain, call("scene.lint", json!({"materials":false})));
        assert_eq!(plain["errors"], 2);
        let suppressed = call(
            "scene.lint",
            json!({"materials":true,"profile":"geometry_only","fail_on":"warning"}),
        );
        assert_eq!(suppressed["suppressed_count"], 6, "{suppressed}");
        assert_eq!(suppressed["ok"], true);
        let scoped = call(
            "scene.lint",
            json!({"materials":true,"objects":["Panel"],"suppress":["missing_texture"],"top":0}),
        );
        assert_eq!(scoped["errors"], 3, "{scoped}");
        assert_eq!(scoped["suppressed_count"], 1);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("maps.json");
        call("scene.lint", json!({"materials":true,"save_baseline":path}));
        assert_eq!(
            call("scene.lint", json!({"materials":true,"baseline":path}))["findings"],
            json!([])
        );
        call(
            "script.run",
            json!({"code":r#"
for(const n of ["N","ORM"]) D.images[n].colorspace_settings.name="Non-Color";
D.objects["Panel"].data.uv_layers.active.uv[1].vector=[1,0];
"#}),
        );
        let fixed = call("scene.lint", args);
        assert_eq!(
            kinds(&fixed),
            ["missing_image", "unlinked_image", "uv_missing"],
            "{fixed}"
        );
    });
}

#[test]
fn material_lint_precision_and_timing() {
    scene(|call| {
        call(
            "script.run",
            json!({"code":SETUP.to_owned()+r#"
for(const name of ["HeroBody","HeroGlass","Hero_UI","Hero.Sky","HeroClay","HeroBackdrop","HeroLamp","HeroLens","Metal","Building"]) {
    const {bs}=make(name);
    bs.inputs["Base Color"].default_value=name==="Building"?[.8,.8,.8,1]:[1,1,1,1];
    if(name==="HeroLens") bs.inputs["Transmission Weight"].default_value=1;
    if(name==="Metal") bs.inputs["Metallic"].default_value=1;
    if(name==="HeroLamp") {
        bs.inputs["Emission Color"].default_value=[1,1,1,1]; bs.inputs["Emission Strength"].default_value=2;
    }
}
for(const coord of ["Object","Generated","External","Uniform","UV"]) {
    const {ob,nt,bs,me}=make(coord); ob.scale=coord==="Uniform"?[-2,2,2]:[3,1,1];
    const tex=nt.nodes.new("ShaderNodeTexCoord"),map=nt.nodes.new("ShaderNodeMapping"),noise=nt.nodes.new("ShaderNodeTexNoise");
    if(coord==="External") tex.object=D.objects["Building"];
    nt.links.new(tex.outputs[coord==="Generated"||coord==="UV"?coord:"Object"],map.inputs["Vector"]);
    nt.links.new(map.outputs["Vector"],noise.inputs["Vector"]);
    nt.links.new(noise.outputs["Fac"],bs.inputs["Roughness"]);
}
const data=make("Correct"); uv(data.me);
const alpha=image(data.nt,"ColorAlpha");
data.nt.links.new(alpha.outputs["Color"],data.bs.inputs["Base Color"]);
data.nt.links.new(alpha.outputs["Alpha"],data.bs.inputs["Roughness"]);
"#}),
        );
        let args = json!({"materials":true});
        let out = call("scene.lint", args.clone());
        assert_eq!(
            kinds(&out),
            [
                "material_albedo_clipped",
                "material_default_roughness",
                "material_no_variation",
                "material_nonuniform_scale",
                "uv_missing"
            ],
            "{out}"
        );
        for r in out["findings"].as_array().unwrap() {
            match r["kind"].as_str().unwrap() {
                "material_nonuniform_scale" => {
                    assert_eq!(r["objects"], json!(["Object"]));
                    assert_eq!(r["ratio"], 3.0);
                }
                "uv_missing" => assert_eq!(r["objects"], json!(["UV"])),
                _ => assert_eq!(r["objects"], json!(["HeroBody"])),
            }
        }
        let mut times = Vec::new();
        for _ in 0..11 {
            let start = Instant::now();
            let again = call("scene.lint", args.clone());
            times.push(start.elapsed());
            assert_eq!(again, out);
        }
        times.sort_unstable();
        eprintln!(
            "scene.lint materials, 16 meshes, warm dispatch median {:?}, max {:?}",
            times[5], times[10]
        );
    });
}

#[test]
fn material_lint_missing_disk_image_ignores_packed_copy() {
    scene(|call| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vanishing.png");
        image::RgbImage::new(8, 8).save(&path).unwrap();
        call(
            "script.run",
            json!({"params":{"path":path},"code":SETUP.to_owned()+r#"
for(const name of ["Packed","File"]) {
    const {me,nt,bs}=make(name); uv(me);
    const i=nt.nodes.new("ShaderNodeTexImage");
    i.image=D.images.load(params.path);
    if(name==="Packed") i.image.pack();
    nt.links.new(i.outputs["Color"],bs.inputs["Base Color"]);
}
"#}),
        );
        let args = json!({"materials":true});
        assert_eq!(call("scene.lint", args.clone())["findings"], json!([]));
        std::fs::remove_file(&path).unwrap();
        let out = call("scene.lint", args);
        assert_eq!(kinds(&out), ["missing_image"], "{out}");
        assert_eq!(out["findings"][0]["objects"], json!(["File"]));
        assert_eq!(out["findings"][0]["filepath"], json!(path));
    });
}

#[test]
fn material_lint_strict_linear_albedo_bounds() {
    scene(|call| {
        // Use the adjacent representable RNA values, not decimal offsets.
        let high = f64::from(0.85_f32.next_up());
        let low = f64::from(0.02_f32.next_down());
        call(
            "script.run",
            json!({"params":{"high":high,"low":low},"code":SETUP.to_owned()+r#"
const {high,low}=params;
for(const [name,rgb] of [
    ["Bright",[high,high,high]],["Dark",[low,low,low]],
    ["AtHigh",[.85,.85,.85]],["AtLow",[.02,.02,.02]],
    ["OneAtHigh",[high,.85,1]],["OneAtLow",[0,.02,low]],
    ["Saturated",[1,0,0]],["NearWhiteMetal",[high,high,high]],
    ["DarkClay",[low,low,low]]
]) {
    const {bs}=make(name);
    bs.inputs["Base Color"].default_value=[...rgb,1];
    if(name==="NearWhiteMetal") bs.inputs["Metallic"].default_value=1;
}
"#}),
        );
        let out = call("scene.lint", json!({"materials":true}));
        assert_eq!(kinds(&out), ["material_albedo_clipped"; 2], "{out}");
        let mut names = out["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["objects"][0].as_str().unwrap())
            .collect::<Vec<_>>();
        names.sort_unstable();
        assert_eq!(names, ["Bright", "Dark"]);
    });
}

#[test]
fn material_lint_build_spare_maps_and_world_scale() {
    scene(|call| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("channel.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([128, 128, 255]))
            .save(&path)
            .unwrap();
        call(
            "script.run",
            json!({"code":SETUP.to_owned()+r#"
make("HeroWorld").ob.scale=[4,1,1];
uv(make("HeroUV").me);
"#}),
        );
        for (object, projection) in [("HeroWorld", "triplanar"), ("HeroUV", "uv")] {
            call(
                "material.build",
                json!({"object":object,"name":object,"projection":projection,
                "images":{"albedo":path,"roughness":path,"metallic":path,"normal":path,"height":path}}),
            );
        }
        let args = json!({"materials":true,"fail_on":"warning"});
        let clean = call("scene.lint", args.clone());
        assert_eq!(clean["findings"], json!([]), "{clean}");
        // Exempt only the spare maps; user errors in built graphs still count.
        call(
            "script.run",
            json!({"code":r#"
const t=D.materials["HeroWorld"].node_tree;
t.nodes.new("ShaderNodeTexImage").image=t.nodes.get("BA Albedo Map").image;
"#}),
        );
        let edited = call("scene.lint", args);
        assert_eq!(kinds(&edited), ["unlinked_image"], "{edited}");
        assert_eq!(edited["findings"][0]["material"], "HeroWorld");
    });
}
