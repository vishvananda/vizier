//! Ordered draw occurrences over game-owned movement and replacement rules.
//!
//! An occurrence can complete, retain a replacement decision, or find no card.
//! Later occurrences never run while that decision is pending. Empty-deck loss
//! bookkeeping, actual cards drawn, event causality and rollback belong to the
//! game: a replacement can consume an occurrence without drawing a card.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Applied,
    /// The game retains this occurrence and its decision. Resume the remainder
    /// only after that occurrence finishes; do not issue it a second time.
    Awaiting,
    Exhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Complete,
    /// No occurrence was started without sufficient host credit.
    Yielded,
    Awaiting,
    Exhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Occurrences applied or retained by the game, not a count of cards drawn.
    pub consumed: u64,
    pub remaining: u64,
    pub stop: Stop,
}

/// One draw occurrence against the current transaction. Implementations must
/// finish its mutations or retain its replacement before returning. They must
/// not grant priority or run state-based actions between occurrences.
pub trait Rules {
    type Error;

    /// # Errors
    /// Refuses a failed rule query or mutation. The caller owns rollback.
    fn next(&mut self) -> Result<Step, Self::Error>;
}

impl<E, F: FnMut() -> Result<Step, E>> Rules for F {
    type Error = E;

    fn next(&mut self) -> Result<Step, E> {
        self()
    }
}

/// Execute an ordered counted request. A zero request does no work. Exhaustion
/// stops the request without issuing later occurrences; an awaiting occurrence
/// is already retained, including when it is the request's final occurrence.
/// This owns rules sequencing, not host work-slice policy.
/// # Errors
/// Propagates the first hook failure without issuing subsequent occurrences.
pub fn advance<R: Rules>(rules: &mut R, count: u64) -> Result<Progress, R::Error> {
    advance_while(rules, count, || true)
}

/// Execute occurrences while host credit covers each attempt. The game chooses
/// a nonzero price for one indivisible occurrence, including an empty-source
/// attempt. A yield neither consumes an occurrence nor invokes its rule hook.
/// The caller must retain the returned remainder before exposing the state.
/// # Errors
/// Propagates the first hook failure; the caller owns transaction rollback.
pub fn advance_with_budget<R: Rules>(
    rules: &mut R,
    count: u64,
    credit: &mut u64,
    price: std::num::NonZeroU64,
) -> Result<Progress, R::Error> {
    advance_while(rules, count, || crate::work::spend(credit, price.get()))
}

fn advance_while<R: Rules>(
    rules: &mut R,
    count: u64,
    mut admitted: impl FnMut() -> bool,
) -> Result<Progress, R::Error> {
    let mut progress = Progress {
        consumed: 0,
        remaining: count,
        stop: Stop::Complete,
    };
    while progress.remaining > 0 {
        if !admitted() {
            progress.stop = Stop::Yielded;
            break;
        }
        let step = rules.next()?;
        match step {
            Step::Exhausted => {
                progress.stop = Stop::Exhausted;
                break;
            }
            Step::Applied | Step::Awaiting => {}
        }
        // Both values stay within the original request, including u64::MAX.
        progress.consumed += 1;
        progress.remaining -= 1;
        if step == Step::Awaiting {
            progress.stop = Stop::Awaiting;
            break;
        }
    }
    Ok(progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_stop_at_exhaustion_and_zero_requests_do_not_attempt_a_draw() {
        let mut calls = 0;
        let mut rules = || {
            calls += 1;
            Ok::<_, ()>(if calls <= 2 {
                Step::Applied
            } else {
                Step::Exhausted
            })
        };
        assert_eq!(
            advance(&mut rules, 0).unwrap(),
            Progress {
                consumed: 0,
                remaining: 0,
                stop: Stop::Complete,
            }
        );
        assert_eq!(
            advance(&mut rules, 5).unwrap(),
            Progress {
                consumed: 2,
                remaining: 3,
                stop: Stop::Exhausted,
            }
        );
        assert_eq!(calls, 3);
        assert_eq!(
            advance(&mut || Ok::<_, ()>(Step::Exhausted), u64::MAX).unwrap(),
            Progress {
                consumed: 0,
                remaining: u64::MAX,
                stop: Stop::Exhausted,
            }
        );
    }

    #[test]
    fn a_retained_occurrence_is_consumed_once_even_at_the_end_of_a_request() {
        for count in [1, 4, u64::MAX] {
            let pending = advance(&mut || Ok::<_, ()>(Step::Awaiting), count).unwrap();
            assert_eq!(
                pending,
                Progress {
                    consumed: 1,
                    remaining: count - 1,
                    stop: Stop::Awaiting,
                }
            );
        }
        let mut calls = 0;
        let mut rules = || {
            calls += 1;
            Ok::<_, ()>(if calls == 2 {
                Step::Awaiting
            } else {
                Step::Applied
            })
        };
        let pending = advance(&mut rules, 5).unwrap();
        assert_eq!(pending.consumed, 2);
        assert_eq!(pending.remaining, 3);
        let resumed = advance(&mut rules, pending.remaining).unwrap();
        assert_eq!(
            resumed,
            Progress {
                consumed: 3,
                remaining: 0,
                stop: Stop::Complete,
            }
        );
        assert_eq!(calls, 5);
    }

    #[test]
    fn a_failed_occurrence_prevents_later_work() {
        let mut calls = 0;
        let result = advance(
            &mut || {
                calls += 1;
                if calls == 2 {
                    Err(17)
                } else {
                    Ok(Step::Applied)
                }
            },
            4,
        );
        assert_eq!(result, Err(17));
        assert_eq!(calls, 2);
    }

    #[test]
    fn sliced_requests_charge_attempts_and_yield_before_the_next_occurrence() {
        let price = std::num::NonZeroU64::new(3).unwrap();
        for credit in 0..=10 {
            let mut remaining = credit;
            let mut calls = 0;
            let progress = advance_with_budget(
                &mut || {
                    calls += 1;
                    Ok::<_, ()>(Step::Applied)
                },
                3,
                &mut remaining,
                price,
            )
            .unwrap();
            assert_eq!(calls, (credit / 3).min(3));
            assert_eq!(progress.consumed, calls);
            assert_eq!(progress.remaining, 3 - calls);
            assert_eq!(remaining, credit - calls * 3);
            assert_eq!(
                progress.stop,
                if calls == 3 {
                    Stop::Complete
                } else {
                    Stop::Yielded
                }
            );
        }
        let mut credit = 0;
        assert_eq!(
            advance_with_budget(&mut || panic!("zero request"), 0, &mut credit, price),
            Ok::<_, ()>(Progress {
                consumed: 0,
                remaining: 0,
                stop: Stop::Complete
            })
        );
    }

    #[test]
    fn sliced_draws_distinguish_replacement_exhaustion_and_host_yield() {
        let price = std::num::NonZeroU64::new(1).unwrap();
        for step in [Step::Applied, Step::Awaiting, Step::Exhausted] {
            let mut credit = 1;
            let result =
                advance_with_budget(&mut || Ok::<_, ()>(step), u64::MAX, &mut credit, price)
                    .unwrap();
            assert_eq!(credit, 0);
            let consumed = u64::from(step != Step::Exhausted);
            assert_eq!(result.consumed, consumed);
            assert_eq!(result.remaining, u64::MAX - consumed);
            assert_eq!(
                result.stop,
                match step {
                    Step::Applied => Stop::Yielded,
                    Step::Awaiting => Stop::Awaiting,
                    Step::Exhausted => Stop::Exhausted,
                }
            );
        }
        let mut credit = 1;
        let result =
            advance_with_budget(&mut || Ok::<_, ()>(Step::Awaiting), 1, &mut credit, price)
                .unwrap();
        assert_eq!(result.remaining, 0);
        assert_eq!(result.stop, Stop::Awaiting);
    }
}
