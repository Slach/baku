//! Blender owns colour conversion and metadata. Ask for stored DEFLATE
//! blocks on the render thread; compress the finished file off-thread.
use super::{FrameCb, frame_png_path};
use ba_protocol::CommandError;
use std::{
    ffi::c_void,
    path::Path,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};

struct Completion {
    progress: FrameCb,
    cancel: fn(),
    queue: SyncSender<i32>,
}

// SAFETY: `run` passes a live Completion for the synchronous frame list. The
// shim calls this on the render thread after closing each native output.
unsafe extern "C" fn written(frame: i32, done: i32, total: i32, progress: f32, data: *mut c_void) {
    let state = unsafe { &*data.cast::<Completion>() };
    // Never let a disconnected queue or a Rust panic escape the C boundary.
    let sent = std::panic::catch_unwind(|| state.queue.send(frame));
    if !matches!(sent, Ok(Ok(()))) || crate::handlers::jobs::is_cancelled() {
        (state.cancel)();
        return;
    }
    unsafe { (state.progress)(frame, done, total, progress, std::ptr::null_mut()) };
}

pub(super) fn run<T>(
    stage: &Path,
    size: [u32; 2],
    cb: FrameCb,
    cancel: fn(),
    draw: impl FnOnce(FrameCb, *mut c_void) -> T,
) -> Result<T, CommandError> {
    thread::scope(|scope| {
        // At most one file being compressed and one waiting. Only the worker
        // holds decoded pixels; no Blender pointers or RNA handles cross threads.
        let cancelled = crate::handlers::jobs::cancel_check();
        let (queue, frames) = sync_channel(1);
        let worker = thread::Builder::new()
            .name("ba-png".into())
            .spawn_scoped(scope, move || {
                for frame in frames {
                    if cancelled() {
                        cancel();
                        return Err(super::cancelled_render());
                    }
                    ba_frames::compress_staged(
                        &frame_png_path(stage, frame),
                        size,
                        ba_protocol::platform::replace_file,
                    )
                    .map_err(|e| {
                        // cancel is the thread-safe shim hook; the active render
                        // owns the engine for this entire scoped operation.
                        cancel();
                        super::io_err(
                            format!("PNG frame {frame}: {e:#}"),
                            "Check output disk space.",
                        )
                    })?;
                }
                Ok::<_, CommandError>(())
            })
            .map_err(|e| super::io_err(format!("Cannot start PNG writer: {e}"), ""))?;
        let mut state = Completion {
            progress: cb,
            cancel,
            queue,
        };
        let result = draw(written, std::ptr::from_mut(&mut state).cast());
        drop(state);
        worker
            .join()
            .map_err(|_| super::io_err("PNG writer panicked", ""))??;
        Ok(result)
    })
}

pub(super) fn eligible(
    eng: &super::BlenderEngine,
    width: i32,
    height: i32,
    percentage: i32,
) -> Option<[u32; 2]> {
    if super::rna_str(eng, "scene.render.engine")? != "CYCLES"
        || !super::cycles_uses_gpu(eng)
        || super::rna_bool(eng, "scene.render.use_multiview")?
        || super::rna_bool(eng, "scene.render.use_border")?
        || super::rna_str(eng, "scene.render.image_settings.color_depth")? != "8"
        || !matches!(
            super::rna_str(eng, "scene.render.image_settings.color_mode")?.as_str(),
            "RGB" | "RGBA"
        )
    {
        return None;
    }
    let value = |n: i32, key| {
        if n > 0 {
            Some(n)
        } else {
            super::rna_i32(eng, key)
        }
    };
    if value(percentage, "scene.render.resolution_percentage")? != 100 {
        return None;
    }
    let w = u32::try_from(value(width, "scene.render.resolution_x")?).ok()?;
    let h = u32::try_from(value(height, "scene.render.resolution_y")?).ok()?;
    // Limit extra decode/encode buffers even for very large film jobs.
    (512 * 512..=4096 * 2160)
        .contains(&w.checked_mul(h)?)
        .then_some([w, h])
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn noop(_: i32, _: i32, _: i32, _: f32, _: *mut c_void) {}

    #[test]
    fn joins_and_propagates_missing_frame_errors() {
        let dir = tempfile::tempdir().unwrap();
        let err = run(
            dir.path(),
            [8, 8],
            noop,
            || {},
            |cb, data| unsafe {
                cb(7, 1, 1, 1., data);
            },
        )
        .unwrap_err();
        assert!(err.message.contains("frame 7"));
    }

    #[test]
    fn cancellation_skips_queued_files_and_signals_the_render() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        static STOPPED: AtomicBool = AtomicBool::new(false);
        let dir = tempfile::tempdir().unwrap();
        let gone = Arc::new(AtomicBool::new(false));
        let result = crate::handlers::jobs::with_request_cancel(gone.clone(), || {
            run(
                dir.path(),
                [640, 480],
                noop,
                || STOPPED.store(true, Ordering::SeqCst),
                |cb, data| {
                    gone.store(true, Ordering::SeqCst);
                    // There is no file for this frame. Opening it would turn a
                    // cancellation into an I/O error.
                    unsafe { cb(1, 1, 1, 1., data) };
                },
            )
        });
        assert_eq!(
            result.unwrap_err().code,
            ba_protocol::ErrorCode::JobCancelled
        );
        assert!(STOPPED.load(Ordering::SeqCst));
    }

    #[test]
    fn completed_frames_are_drained_before_publication() {
        let dir = tempfile::tempdir().unwrap();
        run(
            dir.path(),
            [640, 480],
            noop,
            || {},
            |cb, data| {
                for frame in 1..=5 {
                    let file = std::fs::File::create(frame_png_path(dir.path(), frame)).unwrap();
                    let mut enc = png::Encoder::new(file, 640, 480);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_compression(png::Compression::NoCompression);
                    enc.write_header()
                        .unwrap()
                        .write_image_data(&vec![frame as u8; 640 * 480 * 4])
                        .unwrap();
                    unsafe { cb(frame, frame, 5, frame as f32 / 5., data) };
                }
            },
        )
        .unwrap();
        for frame in 1..=5 {
            let path = frame_png_path(dir.path(), frame);
            assert!(std::fs::metadata(&path).unwrap().len() < 640 * 480);
            assert!(
                image::open(path)
                    .unwrap()
                    .as_bytes()
                    .iter()
                    .all(|&v| v == frame as u8)
            );
        }
    }
}
