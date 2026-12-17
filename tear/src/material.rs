//! M-MAT-1: solid material controls, assignment and idempotence.
//! M-MAT-2: rejection and atomic rollback preserve the modeled scene.
use crate::harness::{AppTest, Choice, Client, Ctx, Daemon, DaemonOpts, script_value, test};
use ba_protocol::ErrorCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tear_host::{ErasedTest, Failure, TestInfo, g};

const BUG: &str = "duplicate-material-slot";
const OBJECTS: [&str; 2] = ["Left", "Right"];

struct Material;
struct App {
    daemon: Daemon,
    c: Client,
}

#[derive(Default, Serialize)]
struct State {
    materials: BTreeMap<String, [f64; 5]>,
    slots: [Vec<String>; 2],
}

#[derive(Serialize, Deserialize)]
enum Op {
    Build { target: usize, tenths: [u8; 5] },
    Batch,
    RejectBatch,
    Invalid,
    Missing,
    Rollback,
}

// Read Blender's editable nodes, not the request stored on the material.
const PROBE: &str = r#"
const materials = {}, sizes = {};
for (const m of D.materials) {
    const t = m.node_tree;
    const surface = [...t.links].some(l => l.to_socket.name === 'Surface' &&
        l.to_node.is_active_output && l.from_node.type === 'BSDF_PRINCIPLED');
    if (!surface) throw new Error('No Principled surface: ' + m.name);
    const control = name => t.nodes.get('BA ' + name).outputs[0].default_value;
    const rgb = control('Color');
    materials[m.name] = [rgb[0], rgb[1], rgb[2], control('Roughness'), control('Metallic')];
    sizes[m.name] = [t.nodes.length, t.links.length];
}
const slots = params.objects.map(name =>
    [...D.objects.get(name).material_slots].map(s => s.material ? s.material.name : null));
return {view: {materials, slots}, sizes};
"#;

fn verify(c: &mut Client, state: &State, prop: &str) -> Result<Value, Failure> {
    let params = json!({"code": PROBE, "params": {"objects": OBJECTS}});
    let mut probe = script_value(&c.call("script.run", params)?.expect_ok(prop)?)?;
    crate::model::compare(&json!(state), &probe["view"])
        .map_err(|m| Failure::assert(format!("{prop}@{}", m.field), m.message()))?;
    Ok(probe["sizes"].take())
}

fn build(c: &mut Client, params: &Value) -> Result<Value, Failure> {
    let r = c
        .call("material.build", params.clone())?
        .expect_ok("M-MAT-1")?;
    if r["name"] != params["name"] {
        return Err(Failure::mismatch(
            "M-MAT-1@name",
            &params["name"],
            &r["name"],
        ));
    }
    Ok(r)
}

impl AppTest for Material {
    type App = App;
    type Action = Op;
    type Reply = Value;
    type State = State;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "material".into(),
            description: Some(
                "M-MAT-1/2: material.build controls, slots, repeat and rollback".into(),
            ),
            max_steps: Some(10),
            bug: Some(BUG.into()),
            ..Default::default()
        }
    }

    fn open(&self, ctx: &mut Ctx<State>) -> Result<App, Failure> {
        let daemon = Daemon::start(&ctx.host, DaemonOpts::direct("material"))?;
        let mut c = daemon.client()?;
        c.ok("session.reset", json!({}))?;
        let code = r#"
            for (const name of params.objects) {
                await bpy.ops.mesh.primitive_cube_add();
                C.active_object.name = name;
            }
        "#;
        c.ok(
            "script.run",
            json!({"params": {"objects": OBJECTS}, "code":code}),
        )?;
        Ok(App { daemon, c })
    }

    fn daemons<'a>(&self, app: &'a mut App) -> Vec<&'a mut Daemon> {
        vec![&mut app.daemon]
    }

    fn choices(&self, _: &App, _: &Ctx<State>) -> Vec<Choice<Op>> {
        let fields = g::object([
            ("target", g::int(0, 2)), // 2 leaves the material unassigned
            ("tenths", g::array(g::int(0, 10)).min_len(5).max_len(5)),
        ]);
        vec![
            Choice::generated("build", g::object([("Build", fields)])).weight(10),
            Choice::exact(Op::Batch).weight(5),
            Choice::exact(Op::RejectBatch).weight(3),
            Choice::exact(Op::Invalid).weight(2),
            Choice::exact(Op::Missing).weight(2),
            Choice::exact(Op::Rollback).weight(4),
        ]
    }

    fn act(&self, app: &mut App, op: Op, ctx: &mut Ctx<State>) -> Result<Value, Failure> {
        let c = &mut app.c;
        match op {
            Op::Build { target, tenths } => {
                let name = format!("Paint{}", ctx.step);
                let v = tenths.map(|n| f64::from(n) / 10.);
                let mut p = json!({"name":name,"color":&v[..3],"roughness":v[3],"metallic":v[4]});
                if let Some(object) = OBJECTS.get(target) {
                    p["object"] = json!(object);
                    ctx.state.slots[target] = vec![name.clone()];
                }
                ctx.state.materials.insert(name, v);
                build(c, &p)?;
                let before = verify(c, &ctx.state, "M-MAT-1")?;
                let reply = build(c, &p)?;
                if ctx.bug(BUG) && p.get("object").is_some() {
                    let code = "D.objects.get(params.object).data.materials.append(D.materials.get(params.name));";
                    c.ok("script.run", json!({"params":p, "code":code}))?;
                }
                let after = verify(c, &ctx.state, "M-MAT-1")?;
                if before != after {
                    return Err(Failure::mismatch("M-MAT-1@graph-size", before, after));
                }
                return Ok(reply);
            }
            Op::Batch => {
                let mut rows = Vec::new();
                for (i, object) in OBJECTS.iter().enumerate() {
                    let name = format!("Batch{i}");
                    let v = ((ctx.step + i) % 10) as f64 / 10.;
                    rows.push(json!({"name":name,"object":object,"color":[v,0.,1.],"roughness":v,"metallic":1.}));
                    ctx.state.slots[i] = vec![name.clone()];
                    ctx.state.materials.insert(name, [v, 0., 1., v, 1.]);
                }
                let p = json!({"materials":rows});
                let first = c.ok("material.build", p.clone())?;
                let before = verify(c, &ctx.state, "M-MAT-1")?;
                let second = c.ok("material.build", p)?;
                let after = verify(c, &ctx.state, "M-MAT-1")?;
                if before != after || first != second {
                    return Err(Failure::mismatch(
                        "M-MAT-1@batch-repeat",
                        json!([before, first]),
                        json!([after, second]),
                    ));
                }
                return Ok(second);
            }
            Op::RejectBatch => {
                let p = json!({"materials":[{"name":"Batch0","object":"Right","metallic":0.},
                    {"name":"Unbakeable","layers":[{"mask":"cavity","strength":1.,"roughness":1.}]}]});
                c.err("M-MAT-2", "material.build", p, ErrorCode::ValidationError)?;
            }
            Op::Invalid => {
                let name = ctx
                    .state
                    .materials
                    .keys()
                    .next()
                    .map_or("Bad", String::as_str);
                let p = json!({"name":name,"object":"Right","roughness":1.1});
                c.err("M-MAT-2", "material.build", p, ErrorCode::ValidationError)?;
            }
            Op::Missing => {
                let p = json!({"name":"Bad","object":"Absent"});
                c.err("M-MAT-2", "material.build", p, ErrorCode::NotFound)?;
            }
            Op::Rollback => {
                // The sentinel proves the build actually assigned the temporary material.
                let code = r#"
                    await ba.material.build({materials:[{name:'Temporary', object:'Left', metallic:1},{name:'Batch1',object:'Right',roughness:0.02}]});
                    throw new Error('undo:' + D.objects.get('Left').active_material.name);
                "#;
                let p = json!({"atomic":true,"code":code});
                let err = c.err("M-MAT-2", "script.run", p, ErrorCode::ScriptError)?;
                let rolled = err
                    .details
                    .as_ref()
                    .is_some_and(|d| d["rolled_back"] == true);
                if !err.message.contains("undo:Temporary") || !rolled {
                    return Err(Failure::assert("M-MAT-2@rollback", format!("{err:?}")));
                }
            }
        }
        verify(c, &ctx.state, "M-MAT-2")
    }
}

pub fn tests() -> Vec<Box<dyn ErasedTest>> {
    vec![test(Material)]
}
