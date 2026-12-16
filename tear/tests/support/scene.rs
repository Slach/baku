use ba_commands::{HandlerRegistry, SessionState};
use ba_protocol::{BaConfig, CommandError, GpuMode};
use ba_spec::SpecRegistry;
use blender_sys::BlenderEngine;
use serde_json::{Value, json};

pub struct Scene<'a> {
    engine: &'a BlenderEngine,
    handlers: HandlerRegistry,
    specs: SpecRegistry,
    pub state: SessionState,
    config: BaConfig,
}

impl<'a> Scene<'a> {
    pub fn new(engine: &'a BlenderEngine) -> Self {
        let mut s = Self {
            engine,
            handlers: HandlerRegistry::new(),
            specs: SpecRegistry::load_all(),
            state: SessionState::new("tear-recent"),
            config: BaConfig {
                gpu: GpuMode::Off,
                cycles_device: "CPU".into(),
                ..Default::default()
            },
        };
        s.ok("session.reset", json!({"width":32,"height":32,"samples":1}));
        s
    }

    #[allow(clippy::result_large_err)]
    pub fn call(&mut self, cmd: &str, params: Value) -> Result<Value, CommandError> {
        self.handlers.dispatch(
            cmd,
            &params,
            self.engine,
            &mut self.state,
            &mut self.config,
            &self.specs,
        )
    }

    pub fn ok(&mut self, cmd: &str, params: Value) -> Value {
        self.call(cmd, params)
            .unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
    }

    pub fn js(&mut self, code: &str) -> Value {
        self.ok("script.run", json!({"code":code}))["result"].take()
    }
}
