//! M-LINT-1/2: drive the same model as tests/mbt_lint.rs through a
//! per-trial daemon and real ba processes, including their exit status.
mod model;
use crate::harness::{self, AppTest, Choice, Client, Ctx, Daemon, DaemonOpts};
use model::{
    ACTIONS,
    Action::{self, *},
    State,
};
use serde_json::{Value, json};
use std::process::Command;
use tear_host::{ErasedTest, Failure, TestInfo};

struct Lint;
struct App {
    daemon: Daemon,
    c: Client,
}

impl App {
    fn cli(&self, op: Action, ctx: &Ctx<State>) -> Result<Value, Failure> {
        let q = ctx.state.query(op, &self.daemon.dir().join("base.json"));
        let mut cmd = Command::new(harness::daemon::bin_tool("ba")?);
        cmd.arg("--socket").arg(self.daemon.socket()).arg("lint");
        for (name, value) in q.as_object().unwrap() {
            if name == "allowlist" && ctx.bug("lint-ignore-allowlist") {
                continue;
            }
            cmd.arg(format!("--{}", name.replace('_', "-")));
            if value != true {
                cmd.arg(
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string()),
                );
            }
        }
        let out = cmd
            .output()
            .map_err(|e| Failure::assert("M-LINT-1@spawn", e.to_string()))?;
        let reply = serde_json::from_slice(&out.stdout)
            .map_err(|_| Failure::assert("M-LINT-1@json", format!("{out:?}")))?;
        let code = ctx
            .state
            .verify(&q, &reply)
            .map_err(|e| Failure::assert("M-LINT-1@diff", e))?;
        if out.status.code() != Some(code) {
            return Err(Failure::assert(
                "P-LINT-6@exit",
                format!("{q}: expected {code}, got {out:?}"),
            ));
        }
        Ok(reply)
    }

    fn render(&mut self, step: usize) -> Result<(), Failure> {
        let path = self.daemon.dir().join(format!("render-{step}.png"));
        self.c.ok("render.frame", json!({"path":path}))?;
        image::open(path).map_err(|e| Failure::assert("M-LINT-2@render", e.to_string()))?;
        Ok(())
    }
}

impl AppTest for Lint {
    type App = App;
    type State = State;
    type Action = Action;
    type Reply = Value;
    fn info(&self) -> TestInfo {
        TestInfo {
            id: "lint".into(),
            description: Some(
                "M-LINT-1/2: live edits, baseline, allowlist, CLI escalation and CPU render".into(),
            ),
            max_steps: Some(20),
            bug: Some("lint-stale-baseline".into()),
            ..Default::default()
        }
    }
    fn open(&self, ctx: &mut Ctx<State>) -> Result<App, Failure> {
        let daemon = Daemon::start(&ctx.host, DaemonOpts::direct("lint"))?;
        let mut c = daemon.client()?;
        c.ok("session.reset", json!({"width":64,"height":64,"samples":1}))?;
        c.ok("script.run", json!({"code":model::START}))?;
        // P-LINT-6: exercise the complete exit matrix even on short traces:
        // clean, warning only, then a randomized crossing plus a UV error.
        let mut app = App { daemon, c };
        for op in [
            Add(true),
            Key(0),
            UV(1),
            UV(-1),
            Key(5 + (ctx.seed % 26) as u8),
            UV(3),
        ] {
            app.c
                .ok("script.run", json!({"code":ctx.state.edit(op).unwrap()}))?;
            if matches!(op, UV(_)) {
                for level in [Advisory, Error, Warning] {
                    app.cli(level, ctx)?;
                }
            }
        }
        ctx.state.edit(Save);
        app.c.ok(
            "scene.lint",
            json!({"save_baseline":app.daemon.dir().join("base.json"),"top":0}),
        )?;
        Ok(app)
    }
    fn choices(&self, _: &App, _: &Ctx<State>) -> Vec<Choice<Action>> {
        ACTIONS
            .iter()
            .map(|&op| Choice::exact(op).weight(if matches!(op, Save | Allow) { 8 } else { 4 }))
            .collect()
    }
    fn act(&self, app: &mut App, op: Action, ctx: &mut Ctx<State>) -> Result<Value, Failure> {
        if let Some(js) = ctx.state.edit(op) {
            app.c.ok("script.run", json!({"code":js}))?;
        }
        if matches!(op, Save) && !ctx.bug("lint-stale-baseline") {
            app.c.ok(
                "scene.lint",
                json!({"save_baseline":app.daemon.dir().join("base.json"),"top":0}),
            )?;
        }
        let reply = app.cli(op, ctx)?;
        if matches!(op, Render) {
            app.render(ctx.step)?;
        }
        Ok(reply)
    }
    fn finish(&self, app: &mut App, ctx: &mut Ctx<State>) -> Result<(), Failure> {
        app.cli(TopZero, ctx)?;
        app.render(ctx.step)
    }
    fn daemons<'a>(&self, app: &'a mut App) -> Vec<&'a mut Daemon> {
        vec![&mut app.daemon]
    }
}
pub fn tests() -> Vec<Box<dyn ErasedTest>> {
    vec![harness::test(Lint)]
}
