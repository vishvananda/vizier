//! CPU clocks for performance budgets.
//!
//! The hosts that run the verification gate are shared, so a test that
//! enforces a time budget reads CPU time: what the work cost, whatever else
//! the machine was doing. Spans, traces and hang watchdogs stay on the wall
//! clock; a slow host makes them late, which is what they are for.

use std::time::Duration;

/// Which CPU clock a budget reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuClock {
    /// The calling thread alone. Right for single-threaded work, and immune
    /// to other tests the harness runs in the same process meanwhile.
    Thread,
    /// Every thread of the process, summed. Right for work that spawns
    /// helpers; it also counts anything else the process does meanwhile.
    Process,
}

impl CpuClock {
    /// CPU time this clock has accumulated so far. Where the platform keeps
    /// no CPU clock this is wall time since the clock was first read.
    #[must_use]
    pub fn now(self) -> Duration {
        #[cfg(unix)]
        if let Some(read) = read_clock(self) {
            return read;
        }
        thread_local! {
            static WALL: std::time::Instant = std::time::Instant::now();
        }
        WALL.with(std::time::Instant::elapsed)
    }
}

/// A budget measurement on one CPU clock, started at construction.
#[derive(Debug, Clone, Copy)]
pub struct CpuTimer {
    clock: CpuClock,
    started: Duration,
}

impl CpuTimer {
    #[must_use]
    pub fn start(clock: CpuClock) -> Self {
        Self {
            clock,
            started: clock.now(),
        }
    }

    /// CPU time consumed since the timer started.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.clock.now().saturating_sub(self.started)
    }
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the CPU clocks are only reachable through the C library"
)]
fn read_clock(clock: CpuClock) -> Option<Duration> {
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanoseconds: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }
    // CLOCK_THREAD_CPUTIME_ID and CLOCK_PROCESS_CPUTIME_ID.
    let id = match (clock, cfg!(target_os = "macos")) {
        (CpuClock::Thread, true) => 16,
        (CpuClock::Thread, false) => 3,
        (CpuClock::Process, true) => 12,
        (CpuClock::Process, false) => 2,
    };
    let mut time = Timespec {
        seconds: 0,
        nanoseconds: 0,
    };
    // SAFETY: the call writes only into `time`, which outlives it.
    let read = unsafe { clock_gettime(id, &raw mut time) };
    (read == 0).then(|| {
        Duration::new(
            u64::try_from(time.seconds).unwrap_or(0),
            u32::try_from(time.nanoseconds).unwrap_or(0),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spin(cycles: u64) -> u64 {
        let mut total = 0_u64;
        for value in 0..cycles {
            total = total.wrapping_add(std::hint::black_box(value).wrapping_mul(31));
        }
        total
    }

    #[test]
    fn thread_clock_counts_this_thread_and_not_a_sleeping_one() {
        let timer = CpuTimer::start(CpuClock::Thread);
        std::hint::black_box(spin(20_000_000));
        let busy = timer.elapsed();
        assert!(busy > Duration::ZERO, "busy loop must consume thread CPU");

        let timer = CpuTimer::start(CpuClock::Thread);
        std::thread::sleep(Duration::from_millis(50));
        let idle = timer.elapsed();
        assert!(
            idle < Duration::from_millis(50),
            "sleeping must not count as thread CPU: {idle:?}"
        );
    }

    #[test]
    fn process_clock_includes_other_threads() {
        let timer = CpuTimer::start(CpuClock::Process);
        let thread_timer = CpuTimer::start(CpuClock::Thread);
        std::thread::spawn(|| std::hint::black_box(spin(20_000_000)))
            .join()
            .expect("worker thread");
        let process = timer.elapsed();
        let thread = thread_timer.elapsed();
        assert!(process > Duration::ZERO);
        assert!(
            process >= thread,
            "process CPU {process:?} must include the worker beyond this thread's {thread:?}"
        );
    }
}
