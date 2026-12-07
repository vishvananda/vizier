//! A work queue over scoped threads. The experiment plays tens of thousands
//! of games and the machine has tens of cores; `rayon` is not a workspace
//! dependency and a queue this small does not justify adding one.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};

/// How many workers to run by default.
///
/// `VIZIER_LEARN_THREADS` overrides it, so two batches can share a machine
/// without each taking every core.
#[must_use]
pub fn threads() -> usize {
    std::env::var("VIZIER_LEARN_THREADS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|threads| *threads > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get)
        })
}

/// Runs `work` over every job, returning results in the jobs' own order.
/// `make` builds one worker-local context per thread, which is how an
/// evaluator holding a scratch buffer is used without sharing it.
pub fn map<Job, Context, Out, Make, Work>(
    jobs: &[Job],
    workers: usize,
    make: Make,
    work: Work,
) -> Vec<Out>
where
    Job: Sync,
    Out: Send,
    Make: Fn() -> Context + Sync,
    Work: Fn(&mut Context, usize, &Job) -> Out + Sync,
{
    let cursor = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Out)>> = Mutex::new(Vec::with_capacity(jobs.len()));
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                let mut context = make();
                loop {
                    let index = cursor.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else { break };
                    let out = work(&mut context, index, job);
                    results.lock().expect("results").push((index, out));
                }
            });
        }
    });
    let mut collected = results.into_inner().expect("results");
    collected.sort_by_key(|(index, _)| *index);
    collected.into_iter().map(|(_, out)| out).collect()
}

/// As [`map`], delivering each result to `sink` on the main thread as it is
/// produced. A capture run streams gigabytes of samples, so holding every
/// result until the end is not an option.
///
/// # Errors
/// Propagates the first error `sink` reports, after the workers finish.
pub(crate) fn stream<Job, Context, Out, Make, Work, Sink>(
    jobs: &[Job],
    workers: usize,
    make: Make,
    work: Work,
    mut sink: Sink,
) -> Result<(), String>
where
    Job: Sync,
    Out: Send,
    Make: Fn() -> Context + Sync,
    Work: Fn(&mut Context, usize, &Job) -> Out + Sync,
    Sink: FnMut(usize, Out) -> Result<(), String>,
{
    let cursor = AtomicUsize::new(0);
    let (sender, receiver) = channel::<(usize, Out)>();
    let mut failure = None;
    // The closures stay borrowed, so every worker shares one of each.
    let make = &make;
    let work = &work;
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            let sender: Sender<(usize, Out)> = sender.clone();
            let cursor = &cursor;
            scope.spawn(move || {
                let mut context = make();
                loop {
                    let index = cursor.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else { break };
                    let out = work(&mut context, index, job);
                    if sender.send((index, out)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        for (index, out) in receiver {
            if failure.is_none()
                && let Err(error) = sink(index, out)
            {
                failure = Some(error);
            }
        }
    });
    failure.map_or(Ok(()), Err)
}
