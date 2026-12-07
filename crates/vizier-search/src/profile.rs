use std::cell::RefCell;

#[cfg(feature = "runtime-profiling")]
type SpanCounts = (u64, u64, u64, u64);

thread_local! {
    static ACTIVE: RefCell<Option<CutoffCounts>> = const { RefCell::new(None) };
}

#[cfg(feature = "runtime-profiling")]
thread_local! {
    /// Per span: inclusive nanos, entries, memo lookups, and **self** nanos
    /// -- the inclusive time less whatever its children spent.
    ///
    /// Inclusive time alone cannot say where the time goes, because the
    /// spans nest and the totals overlap: reading it as a breakdown makes
    /// the outermost span look like the cost of everything under it. Self
    /// time is the part that is actually attributable.
    static SPANS: RefCell<std::collections::BTreeMap<&'static str, SpanCounts>> =
        const { RefCell::new(std::collections::BTreeMap::new()) };
    /// Nanos the children of each currently open span have taken, one entry
    /// per open span. A span adds its own inclusive time to its parent's.
    static CHILD_NANOS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// Characteristic memo lookups so far, which a span reads at its ends.
    static MEMO_LOOKUPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts one characteristic memo lookup for the spans.
#[cfg(feature = "runtime-profiling")]
pub fn record_memo_lookup() {
    MEMO_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
}

/// A timed span of engine work, recorded under its name while a profiling
/// session is active. Without the profiling feature it is nothing at all.
///
/// Spans must nest strictly: self time is kept on a stack, so one that
/// outlives a span opened after it credits the wrong parent and reports
/// numbers that look plausible and are not. Bind a span to `_name` and let
/// scope end it, or `drop` it before opening the next.
#[must_use]
pub struct Span {
    #[cfg(feature = "runtime-profiling")]
    name: &'static str,
    /// Wall time: the thread CPU clock is a system call, too slow for a
    /// span entered hundreds of times per node. A run's total reads the
    /// CPU clock through [`cpu_now`] instead.
    #[cfg(feature = "runtime-profiling")]
    started: Option<std::time::Instant>,
    #[cfg(feature = "runtime-profiling")]
    lookups: u64,
}

/// This thread's CPU time: what the work cost, whatever else the machine
/// was doing. Wall time where the platform keeps no thread clock.
#[cfg(feature = "runtime-profiling")]
#[must_use]
pub fn cpu_now() -> std::time::Duration {
    vizier_core::CpuClock::Thread.now()
}

/// Starts a span; it records when dropped.
#[inline]
pub fn span(name: &'static str) -> Span {
    #[cfg(not(feature = "runtime-profiling"))]
    {
        let _ = name;
        Span {}
    }
    #[cfg(feature = "runtime-profiling")]
    {
        if !ACTIVE.with_borrow(Option::is_some) {
            return Span {
                name,
                started: None,
                lookups: 0,
            };
        }
        CHILD_NANOS.with_borrow_mut(|stack| stack.push(0));
        Span {
            name,
            started: Some(std::time::Instant::now()),
            lookups: MEMO_LOOKUPS.with(std::cell::Cell::get),
        }
    }
}

/// Without the profiling feature a span ends without a record; it still
/// implements `Drop`, so ending one early is a real end.
#[cfg(not(feature = "runtime-profiling"))]
impl Drop for Span {
    fn drop(&mut self) {}
}

#[cfg(feature = "runtime-profiling")]
impl Drop for Span {
    fn drop(&mut self) {
        let Some(started) = self.started else {
            return;
        };
        let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let lookups = MEMO_LOOKUPS.with(std::cell::Cell::get) - self.lookups;
        let children = CHILD_NANOS.with_borrow_mut(|stack| {
            let mine = stack.pop().unwrap_or(0);
            if let Some(parent) = stack.last_mut() {
                *parent += elapsed;
            }
            mine
        });
        let active = ACTIVE.with_borrow(Option::is_some);
        if active {
            SPANS.with_borrow_mut(|spans| {
                let entry = spans.entry(self.name).or_insert((0, 0, 0, 0));
                entry.0 += elapsed;
                entry.1 += 1;
                entry.2 += lookups;
                entry.3 += elapsed.saturating_sub(children);
            });
        }
    }
}

/// Search cutoff counts recorded in the active span session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutoffCounts {
    pub cutoffs: usize,
    pub first_action_cutoffs: usize,
    pub cutoff_actions_tried: usize,
}

/// Start the per-thread instrumentation shared by a game and its searches.
///
/// # Panics
/// Panics when a session is already active on this thread.
pub fn begin() {
    ACTIVE.with_borrow_mut(|active| {
        assert!(active.is_none(), "profiling session is already active");
        *active = Some(CutoffCounts::default());
    });
    #[cfg(feature = "runtime-profiling")]
    SPANS.with_borrow_mut(std::collections::BTreeMap::clear);
}

/// Finish a session, retaining spans for inspection until the next session.
///
/// # Panics
/// Panics when no session is active on this thread.
#[must_use]
pub fn finish() -> CutoffCounts {
    ACTIVE.with_borrow_mut(|active| active.take().expect("profiling session is not active"))
}

/// Counts a beta cutoff and how many actions were tried to reach it.
#[inline]
pub fn record_cutoff(tried: u64) {
    #[cfg(any(test, feature = "profile-counters"))]
    ACTIVE.with_borrow_mut(|active| {
        if let Some(counts) = active.as_mut() {
            counts.cutoffs += 1;
            counts.cutoff_actions_tried += usize::try_from(tried).unwrap_or(usize::MAX);
            if tried == 1 {
                counts.first_action_cutoffs += 1;
            }
        }
    });
    #[cfg(not(any(test, feature = "profile-counters")))]
    let _ = tried;
}

/// Span name, inclusive nanoseconds, entries, memo lookups and self nanoseconds.
#[must_use]
pub fn spans() -> Vec<(&'static str, u64, u64, u64, u64)> {
    #[cfg(feature = "runtime-profiling")]
    {
        SPANS.with_borrow(|spans| {
            spans
                .iter()
                .map(|(name, (nanos, count, lookups, self_nanos))| {
                    (*name, *nanos, *count, *lookups, *self_nanos)
                })
                .collect()
        })
    }
    #[cfg(not(feature = "runtime-profiling"))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutoff_sessions_are_isolated_and_inactive_calls_do_nothing() {
        record_cutoff(9);
        begin();
        record_cutoff(2);
        let other = std::thread::spawn(|| {
            begin();
            record_cutoff(1);
            finish()
        })
        .join()
        .unwrap();
        assert_eq!(
            finish(),
            CutoffCounts {
                cutoffs: 1,
                first_action_cutoffs: 0,
                cutoff_actions_tried: 2
            }
        );
        assert_eq!(
            other,
            CutoffCounts {
                cutoffs: 1,
                first_action_cutoffs: 1,
                cutoff_actions_tried: 1
            }
        );
        begin();
        assert_eq!(finish(), CutoffCounts::default());
    }

    #[cfg(feature = "runtime-profiling")]
    #[test]
    fn inactive_spans_do_not_time_or_enter_the_active_stack() {
        assert!(!ACTIVE.with_borrow(Option::is_some));
        let inactive = span("inactive");
        assert!(inactive.started.is_none());
        CHILD_NANOS.with_borrow(|stack| assert!(stack.is_empty()));

        // An inactive guard may surround a later profiling session without
        // becoming that session's parent or consuming a child stack entry.
        begin();
        let active = span("active");
        record_memo_lookup();
        drop(active);
        drop(inactive);
        let spans = spans();
        let _ = finish();
        CHILD_NANOS.with_borrow(|stack| assert!(stack.is_empty()));
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].0, spans[0].2, spans[0].3), ("active", 1, 1));
    }

    #[cfg(feature = "runtime-profiling")]
    #[test]
    fn nested_active_spans_retain_inclusive_self_time_and_memo_counts() {
        begin();
        let outer = span("outer");
        record_memo_lookup();
        let inner = span("inner");
        record_memo_lookup();
        record_memo_lookup();
        drop(inner);
        record_memo_lookup();
        drop(outer);
        let spans = spans();
        let _ = finish();
        assert_eq!(spans.len(), 2);
        let inner = spans.iter().find(|row| row.0 == "inner").unwrap();
        let outer = spans.iter().find(|row| row.0 == "outer").unwrap();
        assert_eq!((inner.2, inner.3, outer.2, outer.3), (1, 2, 1, 4));
        assert_eq!(inner.1, inner.4);
        assert_eq!(outer.1, outer.4 + inner.1);
        CHILD_NANOS.with_borrow(|stack| assert!(stack.is_empty()));
    }
}
