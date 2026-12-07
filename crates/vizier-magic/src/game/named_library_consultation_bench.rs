//! Run alone with allocation-profiling; setup and zone planning are untimed.

use std::hint::black_box;
use std::time::Instant;

use super::*;
use crate::performance::allocation::{TrackingAllocator, count};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator::new();

fn measure(mut run: impl FnMut(), samples: usize) -> (u128, usize, usize) {
    run();
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let start = Instant::now();
        run();
        times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    let ((), allocations, bytes) = count(run);
    (times[times.len() / 2], allocations, bytes)
}

#[test]
#[ignore = "isolated release timing and allocation measurement"]
fn consultation_lookup_benchmark() {
    for size in [6, 12, 60, 4096] {
        let (engine, _, _) = board(size, None);
        let requests = library_exile_requests(&engine);
        let batch = engine.zone_batch(&requests).unwrap();
        let revealed = requests[6..]
            .iter()
            .map(|request| request.object)
            .collect::<Vec<_>>();
        let mut comparisons = 0_u64;
        let expected = reference_movements(&revealed, &requests, &batch, || comparisons += 1);
        assert_eq!(revealed_movements(&requests[6..], &batch), expected);
        let samples = if size > 60 { 7 } else { 51 };
        let before = measure(
            || {
                black_box(reference_movements(
                    black_box(&revealed),
                    black_box(&requests),
                    black_box(&batch),
                    || {},
                ));
            },
            samples,
        );
        let after = measure(
            || {
                black_box(revealed_movements(
                    black_box(&requests[6..]),
                    black_box(&batch),
                ));
            },
            samples,
        );
        println!(
            "consultation_lookup size={size} revealed={} scan_comparisons={comparisons} indexed_transitions={} indexed_lookups={} before_ns={} after_ns={} before_allocations={} after_allocations={} before_bytes={} after_bytes={}",
            revealed.len(),
            batch.transitions.len(),
            revealed.len(),
            before.0,
            after.0,
            before.1,
            after.1,
            before.2,
            after.2,
        );
    }
}
