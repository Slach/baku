//! Shared reference for the in-engine action programs and daemon/CLI trials.
//! Independent lanes: badge on the front of a box, hollow/solid enclosures,
//! two UV triangles and a mirror-only crossing. No expected state is learned
//! from the daemon, even on save.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

pub const START: &str = r#"
    const sc=C.scene,cam=D.objects.new("Cam",D.cameras.new("Cam"));
    sc.collection.objects.link(cam); sc.camera=cam; cam.location=[0,0,12];
    cam.data.lens=27;
    sc.render.engine="CYCLES"; sc.cycles.use_denoising=false;
    for(const [name,x,size] of [["Body",0,2],["Solid",-4,2],["Bead",4,.25]]) {
        await bpy.ops.mesh.primitive_cube_add({location:[x,0,0],size});
        C.view_layer.objects.active.name=name;
    }
    const p=[],f=[];
    for(const r of [1.5,1]) {
        const n=p.length;
        for(const z of [-r,r]) for(const [x,y] of [[-r,-r],[r,-r],[r,r],[-r,r]]) p.push([x,y,z]);
        for(const t of [[0,3,2,1],[4,5,6,7],[0,1,5,4],[5,1,2,6],[2,3,7,6],[3,0,4,7]])
            f.push((n?t.reverse():t).map(i=>n+i));
    }
    const room=D.meshes.new("Room"); room.from_pydata(p,[],f);
    const shell=D.objects.new("Room",room); sc.collection.objects.link(shell); shell.location=[4,0,0];
    const u=D.objects.new("U",D.meshes.new("U")); sc.collection.objects.link(u); u.location=[0,3,0];
"#;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Add(bool),
    Move(u8),
    Key(u8),
    Hidden,
    Bury,
    UV(i8),
    Permute,
    Card,
    Allow,
    Save,
    Advisory,
    Static,
    Error,
    Warning,
    TopZero,
    Render,
}
use Action::*;
pub const ACTIONS: &[Action] = &[
    Add(false),
    Add(true),
    Move(0),
    Move(5),
    Move(25),
    Key(0),
    Key(30),
    Hidden,
    Bury,
    UV(-1),
    UV(1),
    UV(2),
    UV(3),
    Permute,
    Card,
    Allow,
    Save,
    Advisory,
    Static,
    Error,
    Warning,
    TopZero,
    Render,
];

#[derive(Clone, Copy, Default, Debug, Serialize)]
struct Defects {
    cm: u8,
    buried: bool,
    mirror: bool,
    stretch: i8,
}

#[derive(Default, Debug, Serialize)]
pub struct State {
    now: Defects,
    saved: Defects,
    keyed: bool,
    swapped: bool,
    card: bool,
    allow: bool,
}

impl State {
    /// Produce just the physical edit. A saved reference is a value copy,
    /// never a pointer to live state. Policy is applied only at query time.
    pub fn edit(&mut self, op: Action) -> Option<String> {
        let d = &mut self.now;
        match op {
            Add(_) | Move(_) | Key(_) => {
                let add = matches!(op, Add(_));
                match op {
                    Add(keyed) => {
                        self.keyed = keyed;
                        d.cm = 15;
                    }
                    Move(n) => d.cm = n,
                    Key(n) => {
                        self.keyed = true;
                        d.cm = n;
                    }
                    _ => unreachable!(),
                }
                let x = if d.cm == 0 {
                    2.
                } else {
                    1.4 - f64::from(d.cm) / 100.
                };
                Some(format!(
                    r#"
                    if ({add}) {{
                        const old=D.objects.get("Pin"); if(old) D.objects.remove(old);
                        await bpy.ops.mesh.primitive_cube_add({{size:.8}});
                        C.view_layer.objects.active.name="Pin";
                    }}
                    const pin=D.objects["Pin"]; pin.location=[{x},.1,.95];
                    if ({keyed}) pin.keyframe_insert("location",{{frame:1}});
                "#,
                    keyed = self.keyed
                ))
            }
            Hidden => {
                d.mirror = !d.mirror;
                Some(if d.mirror {r#"
                    for(const [name,verts] of [["Mirror",[[2,0,0],[4,0,0],[2,2,0]]],["Wall",[[-2.5,0,-1],[-2.5,0,1],[-2.5,3,0]]]]) {
                        const me=D.meshes.new(name); me.from_pydata(verts,[],[[0,1,2]]);
                        const ob=D.objects.new(name,me); C.scene.collection.objects.link(ob); ob.location=[0,-6,0];
                    }
                    const ob=D.objects["Mirror"]; ob.modifiers.new("Mirror","MIRROR"); ob.hide_viewport=true;
                "#}else{r#"for(const n of ["Mirror","Wall"]) D.objects.remove(D.objects[n]);"#}.into())
            }
            Bury => {
                d.buried = !d.buried;
                Some(format!(
                    "D.objects['Bead'].location=[{},0,0]",
                    if d.buried { -4 } else { 4 }
                ))
            }
            UV(_) | Permute => {
                if let UV(a) = op {
                    d.stretch = a;
                } else {
                    self.swapped = !self.swapped;
                }
                Some(format!(
                    r#"
                    const order={swap}?[4,5,3,1,2,0]:[0,1,2,3,4,5];
                    const uv=[[0,0],[{a},0],[0,1],[0,0],[1,0],[0,1]];
                    D.objects["U"].data=D.meshes.new("Edited");
                    bulk.mesh_upload({{object:"U",positions:new Float32Array([0,0,0,1,0,0,0,1,0,2,0,0,3,0,0,2,1,0]),
                        face_vertices:new Int32Array(order),face_sizes:new Int32Array([3,3]),
                        uvs:new Float32Array(order.flatMap(i=>uv[i]))}});
                "#,
                    swap = self.swapped,
                    a = d.stretch
                ))
            }
            Card => {
                self.card = !self.card;
                Some(if self.card {r#"await bpy.ops.mesh.primitive_plane_add({size:1.2,location:[.9,.1,3]}); C.view_layer.objects.active.name="Card";"#}
                    else {r#"D.objects.remove(D.objects["Card"])"#}.into())
            }
            Allow => {
                self.allow = !self.allow;
                None
            }
            Save => {
                self.saved = self.now;
                None
            }
            _ => None,
        }
    }

    pub fn query(&self, op: Action, path: &Path) -> Value {
        let mut q = match op {
            Advisory => json!({}),
            Static => json!({"include_static":true}),
            Error => json!({"include_static":true,"fail_on":"error"}),
            Warning => json!({"include_static":true,"fail_on":"warning"}),
            TopZero => json!({"baseline":path,"top":0,"fail_on":"warning"}),
            _ => json!({"baseline":path}),
        };
        if self.allow {
            q["allowlist"] = json!([{"a":"Pin","b":"Body","reason":"fastener"}]);
        }
        q
    }

    /// Exact set, levels, changes and escalation. Comparing by identity
    /// intentionally does not prescribe ranking among ties.
    pub fn verify(&self, q: &Value, out: &Value) -> Result<i32, String> {
        let compare = q["baseline"].is_string();
        let statics = compare || q["include_static"] == true;
        let d = self.now;
        let old = if compare {
            self.saved
        } else {
            Defects::default()
        };
        let mut expected = vec![];
        if !self.allow && (self.keyed || statics) && d.cm > old.cm {
            expected.push(("clipping", json!(["Body", "Pin"]), true, old.cm > 0));
        }
        if statics && d.buried && !old.buried {
            expected.push(("containment", json!(["Bead", "Solid"]), true, false));
        }
        if statics && d.mirror && !old.mirror {
            expected.push(("clipping", json!(["Mirror", "Wall"]), true, false));
        }
        if d.stretch < 0 && old.stretch >= 0 {
            expected.push(("uv_flipped", json!(["U"]), false, false));
        }
        if d.stretch > 1 && d.stretch > old.stretch {
            expected.push((
                "uv_anisotropy",
                json!(["U"]),
                d.stretch > 2,
                old.stretch > 1,
            ));
        }
        let errors = expected.iter().filter(|e| e.2).count();
        let warnings = expected.len() - errors;
        let fail = match q["fail_on"].as_str() {
            Some("warning") => !expected.is_empty(),
            Some("error") => errors > 0,
            _ => false,
        };
        let mismatch = || format!("{self:?} query={q} expected={expected:?} got={out}");
        let rows = out["findings"].as_array().ok_or_else(mismatch)?;
        let top_zero = q["top"] == 0;
        if out["errors"] != errors
            || out["warnings"] != warnings
            || out["ok"] != !fail
            || rows.len() != if top_zero { 0 } else { expected.len() }
        {
            return Err(mismatch());
        }
        if !top_zero {
            for (kind, names, error, worse) in &expected {
                let row = rows
                    .iter()
                    .find(|r| r["kind"] == *kind && r["objects"] == *names)
                    .ok_or_else(mismatch)?;
                let change = if !compare {
                    Value::Null
                } else if *worse {
                    json!("increased")
                } else {
                    json!("new")
                };
                if row["severity"] != if *error { "error" } else { "warning" }
                    || row["change"] != change
                    || row["frame"] != 1
                    || row["frames_affected"] != 1
                {
                    return Err(mismatch());
                }
                if names[0] == "Body"
                    && (row["visible"] != !self.card
                        || !row["depth_mm"]["max"]
                            .as_f64()
                            .is_some_and(|v| (v - 10. * f64::from(d.cm)).abs() < 0.001))
                {
                    return Err(mismatch());
                }
                if *kind == "uv_anisotropy"
                    && !row["ratio"]
                        .as_f64()
                        .is_some_and(|v| (v - f64::from(d.stretch)).abs() < 1e-8)
                {
                    return Err(mismatch());
                }
            }
        }
        Ok(if fail { 6 } else { 0 })
    }
}
