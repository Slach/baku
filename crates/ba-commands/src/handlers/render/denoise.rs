//! Select GPU OpenImageDenoise for an unconfigured Cycles render only.
//! Keep the RNA default stock: it is also read by CPU sessions, scripts and file saves.
use super::{cycles_device_state, render_console, rna_str};
use crate::handlers::{
    asset::{Handles, rna::R},
    jobs,
};
use ba_protocol::{CommandError, ErrorCode};
use blender_sys::{BlenderEngine, rna};

#[path = "denoise_policy.rs"]
mod policy;

const KEY: &str = "denoising_use_gpu";

struct Override {
    _handles: Handles,
    cycles: R,
    armed: bool,
}

impl Override {
    fn install(eng: &BlenderEngine, engine: Option<&str>) -> Option<Self> {
        if !eng.gpu_enabled()
            || !engine.map_or_else(
                || rna_str(eng, "scene.render.engine").as_deref() == Some("CYCLES"),
                |name| name == "CYCLES",
            )
        {
            return None;
        }
        let state = cycles_device_state(eng);
        if !policy::supported(
            &state.compute_type,
            &state.scene_device,
            state.devices_enabled,
        ) {
            return None;
        }
        let handles = Handles::acquire().ok()?;
        let cycles = R::context().ok()?.ptr("scene").ok()?.ptr("cycles").ok()?;
        if !policy::prefer_gpu(
            cycles.boolean("use_denoising").ok()?,
            &cycles.string("denoiser").ok()?,
            rna::is_property_set(cycles.0, KEY).ok()?,
        ) {
            return None;
        }
        cycles.set_bool(KEY, true).ok()?;
        Some(Self {
            _handles: handles,
            cycles,
            armed: true,
        })
    }

    fn restore(&mut self) -> Result<(), CommandError> {
        if self.armed {
            // Writing false would leave an explicit opt-out on the next render.
            rna::idprop_remove(self.cycles.0, KEY).map_err(super::map_err)?;
            self.armed = false;
        }
        Ok(())
    }
}

impl Drop for Override {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

pub(super) fn render<T>(
    eng: &BlenderEngine,
    engine: Option<&str>,
    mut draw: impl FnMut() -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let metal = super::local_metal(eng, engine);
    let mut draw = || super::retry_cold_metal(metal, &mut draw);
    let Some(mut guard) = Override::install(eng, engine) else {
        return draw();
    };
    // A failed attempt's console diagnostics must not contaminate the CPU retry.
    // Both draws stay inside GPU admission, before any public file is published.
    let (result, log) = render_console::attempt(&mut draw);
    guard.restore()?;
    if retry(&result, &log, jobs::is_cancelled()) {
        drop(result);
        eprintln!("[baku] GPU denoising ran out of memory; retrying with CPU OpenImageDenoise");
        return draw();
    }
    render_console::copy_to_console(&log);
    result
}

fn retry<T>(result: &Result<T, CommandError>, log: &[u8], cancelled: bool) -> bool {
    if cancelled {
        return false;
    }
    match result {
        Err(e) if e.code != ErrorCode::BlenderError || e.details.is_some() => false,
        Err(e) if render_console::is_out_of_memory(&e.message) => true,
        _ => render_console::is_out_of_memory(&String::from_utf8_lossy(log)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_only_memory_failures_and_never_after_cancellation() {
        let oom = b"OpenImageDenoise: out of memory";
        let fail = |code| Err::<(), _>(CommandError::new(code, "out of GPU memory"));
        assert!(retry(&Ok(()), oom, false));
        assert!(retry(&fail(ErrorCode::BlenderError), b"", false));
        assert!(!retry(&Ok(()), b"Rendering", false));
        assert!(!retry(&fail(ErrorCode::BlenderError), oom, true));
        assert!(!retry(&fail(ErrorCode::JobCancelled), oom, false));
        assert!(!retry(&fail(ErrorCode::InternalError), oom, false));
    }

    // Run alone: Blender init and console capture both own process-wide state.
    #[test]
    #[ignore = "requires an isolated GPU process"]
    fn gpu_oom_restores_unset_before_cpu_retry_and_respects_opt_out() {
        let eng = BlenderEngine::init_default(true).unwrap();
        eng.file_reset(64, 64, 1, 24).unwrap();
        super::super::activate_cycles_device(&eng, "AUTO").unwrap();
        eng.rna_set_str("scene.render.engine", "CYCLES").unwrap();
        eng.rna_set_str("scene.cycles.device", "GPU").unwrap();
        eng.rna_set_bool("scene.cycles.use_denoising", true)
            .unwrap();
        let _handles = Handles::acquire().unwrap();
        let cycles = R::context()
            .unwrap()
            .ptr("scene")
            .unwrap()
            .ptr("cycles")
            .unwrap();
        let state = || {
            (
                cycles.boolean(KEY).unwrap(),
                rna::is_property_set(cycles.0, KEY).unwrap(),
            )
        };
        assert_eq!(state(), (false, false));

        let mut attempts = Vec::new();
        let result = render(&eng, None, || {
            attempts.push(state());
            if attempts.len() == 1 {
                return Err(CommandError::new(
                    ErrorCode::BlenderError,
                    "OIDN error: out of memory",
                ));
            }
            Ok(42)
        });
        assert_eq!(result.unwrap(), 42);
        assert_eq!(attempts, [(true, true), (false, false)]);
        assert_eq!(state(), (false, false));

        cycles.set_bool(KEY, false).unwrap();
        let mut attempts = 0;
        let result: Result<(), _> = render(&eng, None, || {
            attempts += 1;
            assert_eq!(state(), (false, true));
            Err(CommandError::new(ErrorCode::BlenderError, "out of memory"))
        });
        assert!(result.is_err());
        assert_eq!(attempts, 1);
        assert_eq!(state(), (false, true));
    }
}
