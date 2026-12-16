//! Bounded work sharing for independent items. Results (including errors)
//! are consumed in input order, never in worker completion order.
use anyhow::Result;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

pub(crate) fn workers(pixels: u64) -> usize {
    // Keep at most ~32M pixels of decoder/encoder working sets in flight.
    let memory = ((32 << 20) / pixels.max(1)).clamp(1, 24) as usize;
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(memory)
}

pub(crate) fn map<T: Send>(
    count: usize,
    limit: usize,
    f: impl Fn(usize) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    let width = limit.min(count);
    if width <= 1 {
        return (0..count).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let mut jobs = Vec::new();
        for _ in 0..width {
            jobs.push(thread::Builder::new().spawn_scoped(scope, || {
                let mut done = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        break;
                    }
                    let result = f(i);
                    if result.is_err() {
                        next.store(count, Ordering::Relaxed);
                    }
                    done.push((i, result));
                }
                done
            })?);
        }
        let mut results = Vec::with_capacity(count);
        for job in jobs {
            results.extend(job.join().unwrap());
        }
        results.sort_unstable_by_key(|x| x.0);
        results.into_iter().map(|(_, result)| result).collect()
    })
}
