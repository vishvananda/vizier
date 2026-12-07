use serde::Serialize;
use std::time::Instant;
#[path = "process_counters.rs"]
mod process_counters;
#[path = "thread_clock.rs"]
mod thread_clock;

#[derive(Serialize)]
pub struct Sample {
    pub engine: String,
    pub operation: String,
    pub round: usize,
    pub units: usize,
    pub nanoseconds: u128,
    pub cpu_nanoseconds: Option<u128>,
    pub process_instructions: Option<u64>,
    pub process_cycles: Option<u64>,
    pub allocations: u64,
    pub allocated_bytes: u64,
    pub peak_extra_live_bytes: u64,
}

pub fn measure(
    engine: &str,
    operation: &str,
    round: usize,
    units: usize,
    f: impl FnOnce(),
) -> Sample {
    #[cfg(feature = "allocations")]
    crate::allocation::begin();
    let counters_start = process_counters::snapshot();
    let cpu_start = thread_clock::nanoseconds();
    let start = Instant::now();
    f();
    let nanoseconds = start.elapsed().as_nanos();
    let cpu_nanoseconds = cpu_start
        .zip(thread_clock::nanoseconds())
        .and_then(|(start, end)| end.checked_sub(start));
    let counters = counters_start
        .zip(process_counters::snapshot())
        .and_then(|(start, end)| end.since(start));
    #[cfg(feature = "allocations")]
    let (allocations, allocated_bytes, peak_extra_live_bytes) = crate::allocation::end();
    #[cfg(not(feature = "allocations"))]
    let (allocations, allocated_bytes, peak_extra_live_bytes) = (0, 0, 0);
    Sample {
        engine: engine.into(),
        operation: operation.into(),
        round,
        units,
        nanoseconds,
        cpu_nanoseconds,
        process_instructions: counters.map(|counts| counts.instructions),
        process_cycles: counters.map(|counts| counts.cycles),
        allocations,
        allocated_bytes,
        peak_extra_live_bytes,
    }
}
