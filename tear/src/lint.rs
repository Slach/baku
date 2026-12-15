//! M-LINT-1: a saved contact, an edit and a recheck through the real CLI.
//! The model knows only two distances in centimetres, never the mesh or BVH.
use crate::harness::{self, AppTest, Choice, Client, Ctx, Daemon, DaemonOpts};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::process::Command;
use tear_host::{ErasedTest, Failure, TestInfo};

struct Lint;
struct App {
    daemon: Daemon,
    c: Client,
}

#[derive(Default, Serialize)]
struct State {
    baseline: i32,
    depth: i32,
}

#[derive(Serialize, Deserialize)]
enum Op {
    Save,
    Move(i32),
    Allow,
}

impl AppTest for Lint {
    type App = App;
    type State = State;
    type Action = Op;
    type Reply = Value;
    fn info(&self) -> TestInfo {
        TestInfo {
            id: "lint".into(),
            description: Some(
                "M-LINT-1: edit / accept / compare intentional contacts; advisory CLI exit".into(),
            ),
            max_steps: Some(12),
            bug: Some("lint-stale-baseline".into()),
            ..Default::default()
        }
    }

    fn open(&self, ctx: &mut Ctx<State>) -> Result<App, Failure> {
        let daemon = Daemon::start(&ctx.host, DaemonOpts::direct("lint"))?;
        let mut c = daemon.client()?;
        c.ok("session.reset", json!({}))?;
        c.ok(
            "script.run",
            json!({"code":r#"
            for(const [name,x,size] of [["Body",0,2],["Buckle",1.25,0.8]]) {
                await bpy.ops.mesh.primitive_cube_add({location:[x,0.1,0],size});
                C.view_layer.objects.active.name=name;
            }
        "#}),
        )?;
        c.ok(
            "scene.lint",
            json!({"save_baseline":daemon.dir().join("base.json")}),
        )?;
        ctx.state = State {
            depth: 15,
            baseline: 15,
        };
        Ok(App { daemon, c })
    }

    fn choices(&self, _: &App, _: &Ctx<State>) -> Vec<Choice<Op>> {
        let mut choices = vec![Choice::exact(Op::Save), Choice::exact(Op::Allow)];
        choices.extend([0, 5, 15, 25, 30].map(|n| Choice::exact(Op::Move(n))));
        choices
    }

    fn act(&self, app: &mut App, op: Op, ctx: &mut Ctx<State>) -> Result<Value, Failure> {
        let file = app.daemon.dir().join("base.json");
        let allow = matches!(op, Op::Allow);
        match op {
            Op::Move(n) => {
                ctx.state.depth = n;
                let x = if n == 0 {
                    2.
                } else {
                    1.4 - f64::from(n) / 100.
                };
                app.c.ok(
                    "script.run",
                    json!({"code":format!("D.objects['Buckle'].location=[{x},0.1,0]")}),
                )?;
            }
            Op::Save => {
                if !ctx.bug("lint-stale-baseline") {
                    app.c
                        .ok("scene.lint", json!({"save_baseline":file,"top":0}))?;
                }
                ctx.state.baseline = ctx.state.depth;
            }
            Op::Allow => {}
        }
        let count = i32::from(!allow && ctx.state.depth > ctx.state.baseline);
        let mut reply = Value::Null;
        for strict in [false, true] {
            let mut cmd = Command::new(harness::daemon::bin_tool("ba")?);
            cmd.arg("--socket")
                .arg(app.daemon.socket())
                .args(["lint", "--baseline"])
                .arg(&file);
            if strict {
                cmd.args(["--top", "0", "--fail-on", "error"]);
            }
            if allow {
                cmd.args([
                    "--allowlist",
                    r#"[{"a":"Buckle","b":"Body","reason":"sewn"}]"#,
                ]);
            }
            let out = cmd
                .output()
                .map_err(|e| Failure::assert("M-LINT-1@spawn", e.to_string()))?;
            reply = serde_json::from_slice(&out.stdout).unwrap_or_default();
            let fail = strict && count > 0;
            if out.status.code() != Some(if fail { 6 } else { 0 })
                || reply["ok"] == fail
                || reply["errors"] != count
                || reply["findings"].as_array().map(Vec::len)
                    != Some(if strict { 0 } else { count as usize })
            {
                return Err(Failure::assert(
                    "M-LINT-1@diff",
                    format!("expected {count}, strict={strict}, got {out:?}"),
                ));
            }
        }
        Ok(reply)
    }
    fn daemons<'a>(&self, app: &'a mut App) -> Vec<&'a mut Daemon> {
        vec![&mut app.daemon]
    }
}
pub fn tests() -> Vec<Box<dyn ErasedTest>> {
    vec![harness::test(Lint)]
}
