//! Process-wide retired instructions and cycles, sampled around measured work.
//! macOS accounts these across the process's threads. The raw-game harness runs
//! its engines serially; preparation and verification are outside the interval.
//! Counts include kernel work charged to the process and counter/clock reads.
//! Batch games to amortize that overhead. Cycles still reflect memory stalls.

#[derive(Clone, Copy)]
pub struct Snapshot {
    pub instructions: u64,
    pub cycles: u64,
}

impl Snapshot {
    pub fn since(self, before: Self) -> Option<Self> {
        let instructions = self.instructions.checked_sub(before.instructions)?;
        let cycles = self.cycles.checked_sub(before.cycles)?;
        // Unsupported counters may succeed while returning zero. Never report
        // that as a zero-cost engine operation.
        (instructions > 0 && cycles > 0).then_some(Self {
            instructions,
            cycles,
        })
    }
}

#[cfg(all(target_os = "macos", feature = "instruction-counts"))]
pub fn snapshot() -> Option<Snapshot> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    // SAFETY: the V4 flavor writes a rusage_info_v4 into this correctly sized,
    // aligned buffer. No pointer escapes the call; only success is read.
    let result = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            usage.as_mut_ptr().cast::<libc::rusage_info_t>(),
        )
    };
    if result != 0 {
        return None;
    }
    // SAFETY: proc_pid_rusage succeeded and initialized the V4 result above.
    let usage = unsafe { usage.assume_init() };
    Some(Snapshot {
        instructions: usage.ri_instructions,
        cycles: usage.ri_cycles,
    })
}

#[cfg(not(all(target_os = "macos", feature = "instruction-counts")))]
pub fn snapshot() -> Option<Snapshot> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_decreasing_counters_are_not_zero_cost_samples() {
        let before = Snapshot {
            instructions: 10,
            cycles: 20,
        };
        assert!(before.since(before).is_none());
        assert!(
            Snapshot {
                instructions: 9,
                cycles: 30
            }
            .since(before)
            .is_none()
        );
        assert!(
            Snapshot {
                instructions: 11,
                cycles: 19
            }
            .since(before)
            .is_none()
        );
        let delta = Snapshot {
            instructions: 14,
            cycles: 27,
        }
        .since(before)
        .unwrap();
        assert_eq!((delta.instructions, delta.cycles), (4, 7));
    }

    #[cfg(all(target_os = "macos", feature = "instruction-counts"))]
    #[test]
    fn native_counter_reports_work_in_this_process() {
        let before = snapshot().expect("macOS process counters");
        let mut value = 1_u64;
        for _ in 0..100_000 {
            value = std::hint::black_box(value)
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
        }
        std::hint::black_box(value);
        let delta = snapshot()
            .unwrap()
            .since(before)
            .expect("supported, increasing counters");
        assert!(delta.instructions >= 100_000);
    }
}
