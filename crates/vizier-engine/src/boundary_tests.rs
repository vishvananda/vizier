use std::num::NonZeroUsize;

use crate::boundary::{AfterStateBased, Continuation, Phase, Rules, advance, advance_rules};
use crate::state_based::{BatchDerivation, ChoiceProgress};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    StateBased,
    Placement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    Removed(u8),
    Placed(u8),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct State {
    removed: u8,
    placed: u8,
    choose_batch: bool,
    choose_placement: bool,
    events: Vec<Event>,
}

fn at(phase: Phase, data: usize) -> Continuation<usize> {
    Continuation { phase, data }
}

impl Rules for State {
    type Action = u8;
    type Causality = usize;
    type Choice = Choice;
    type Error = ();

    fn derive(&mut self) -> Result<BatchDerivation<u8, Choice>, ()> {
        Ok(if self.choose_batch {
            BatchDerivation::Awaiting(Choice::StateBased)
        } else {
            BatchDerivation::Actions(
                (self.removed == self.placed && self.removed < 3)
                    .then_some(self.removed + 1)
                    .into_iter()
                    .collect(),
            )
        })
    }
    fn apply(&mut self, parent: &mut usize, actions: Vec<u8>) -> Result<(), ()> {
        for value in actions {
            self.events.push(Event::Removed(value));
            self.removed = value;
            *parent += 1;
        }
        Ok(())
    }
    fn after_state_based(&mut self, parent: &mut usize) -> Result<AfterStateBased<Choice>, ()> {
        if self.placed == self.removed {
            return Ok(AfterStateBased::Complete);
        }
        if self.choose_placement {
            return Ok(AfterStateBased::Awaiting(Choice::Placement));
        }
        self.placed = self.removed;
        self.events.push(Event::Placed(self.placed));
        *parent += 1;
        Ok(AfterStateBased::Recheck)
    }
}
fn slice(
    state: &mut State,
    parent: Continuation<usize>,
    budget: usize,
) -> ChoiceProgress<Continuation<usize>, Choice> {
    advance_rules(state, parent, NonZeroUsize::new(budget).unwrap()).unwrap()
}

#[test]
fn placement_rechecks_state_actions_before_the_next_pass_or_priority() {
    let mut expected = State::default();
    assert_eq!(
        slice(&mut expected, at(Phase::StateBased, 0), 7),
        ChoiceProgress::Complete(at(Phase::WaitingWork, 6))
    );
    assert_eq!(
        expected.events,
        vec![
            Event::Removed(1),
            Event::Placed(1),
            Event::Removed(2),
            Event::Placed(2),
            Event::Removed(3),
            Event::Placed(3),
        ]
    );
    for budget in 1..=8 {
        let mut state = State::default();
        let mut continuation = at(Phase::StateBased, 0);
        loop {
            match slice(&mut state, continuation, budget) {
                ChoiceProgress::Complete(parent) => {
                    assert_eq!(parent, at(Phase::WaitingWork, 6));
                    break;
                }
                ChoiceProgress::Yielded(parent) => {
                    continuation = parent;
                    state = state.clone();
                }
                ChoiceProgress::Awaiting { .. } => panic!("no choice requested"),
            }
        }
        assert_eq!(state, expected);
    }
}

#[test]
fn choices_suspend_both_stages_without_repeating_completed_work() {
    let mut state = State {
        choose_batch: true,
        choose_placement: true,
        ..State::default()
    };
    assert_eq!(
        slice(&mut state, at(Phase::StateBased, 0), 10),
        ChoiceProgress::Awaiting {
            continuation: at(Phase::StateBased, 0),
            choice: Choice::StateBased,
        }
    );
    assert!(state.events.is_empty());
    state.choose_batch = false;
    assert_eq!(
        slice(&mut state, at(Phase::StateBased, 0), 10),
        ChoiceProgress::Awaiting {
            continuation: at(Phase::WaitingWork, 1),
            choice: Choice::Placement,
        }
    );
    assert_eq!(state.events, vec![Event::Removed(1)]);
    state = state.clone();
    state.choose_placement = false;
    assert_eq!(
        slice(&mut state, at(Phase::WaitingWork, 1), 1),
        ChoiceProgress::Yielded(at(Phase::StateBased, 2))
    );
    assert_eq!(state.events, vec![Event::Removed(1), Event::Placed(1)]);
    assert_eq!(
        slice(&mut state, at(Phase::StateBased, 2), 5),
        ChoiceProgress::Complete(at(Phase::WaitingWork, 6))
    );
}

#[test]
fn a_failed_waiting_pass_cannot_recheck_or_complete() {
    let mut state = State::default();
    let mut checks = 0;
    let result = advance(
        &mut state,
        Continuation {
            phase: Phase::StateBased,
            data: (),
        },
        NonZeroUsize::new(10).unwrap(),
        |_| {
            checks += 1;
            Ok::<_, &str>(BatchDerivation::<(), ()>::Actions(vec![]))
        },
        |_, (), _| panic!("empty batch"),
        |state, ()| {
            state.events.push(Event::Placed(1));
            Err("placement failed")
        },
    );
    assert_eq!(result, Err("placement failed"));
    assert_eq!(checks, 1);
    // As with batch application failure, the enclosing transaction rolls back.
    assert_eq!(state.events, vec![Event::Placed(1)]);
}

#[test]
fn a_stable_boundary_can_complete_on_its_last_budget_unit() {
    let mut state = State {
        removed: 3,
        placed: 3,
        ..State::default()
    };
    assert_eq!(
        slice(&mut state, at(Phase::StateBased, 6), 1),
        ChoiceProgress::Complete(at(Phase::WaitingWork, 6))
    );
    assert!(state.events.is_empty());
}

#[test]
fn a_partial_placement_pass_resumes_before_any_state_check() {
    let mut state = 0;
    let pending = advance(
        &mut state,
        at(Phase::StateBased, 0),
        NonZeroUsize::new(1).unwrap(),
        |_| Ok::<_, ()>(BatchDerivation::<(), ()>::Actions(vec![])),
        |_, _, _| panic!("no state-based actions yet"),
        |state, count| {
            *state = 1;
            *count += 1;
            Ok(AfterStateBased::Awaiting(()))
        },
    )
    .unwrap();
    let ChoiceProgress::Awaiting { continuation, .. } = pending else {
        panic!("placement decision");
    };
    assert_eq!(continuation, at(Phase::WaitingWork, 1));
    // One trigger has been placed and another needs an answer. Even if placing
    // the first made actions applicable, finish this placement pass first.
    let progress = advance(
        &mut state,
        continuation,
        NonZeroUsize::new(1).unwrap(),
        |_| -> Result<BatchDerivation<(), ()>, ()> {
            panic!("must not check actions halfway through a placement pass")
        },
        |_, _, _| panic!("must not apply actions halfway through a placement pass"),
        |state, count| {
            assert_eq!(*state, 1);
            *state = 2;
            *count += 1;
            Ok(AfterStateBased::Recheck)
        },
    )
    .unwrap();
    assert_eq!(progress, ChoiceProgress::Yielded(at(Phase::StateBased, 2)));
    assert_eq!(state, 2);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    Derive,
    Apply,
    Waiting,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Metered {
    state: State,
    calls: Vec<Hook>,
    fail: Option<Hook>,
}
impl Metered {
    fn call(&mut self, hook: Hook) -> Result<(), Hook> {
        self.calls.push(hook);
        if self.fail == Some(hook) {
            Err(hook)
        } else {
            Ok(())
        }
    }
}
impl Rules for Metered {
    type Action = u8;
    type Causality = usize;
    type Choice = Choice;
    type Error = Hook;

    fn derive(&mut self) -> Result<BatchDerivation<u8, Choice>, Hook> {
        self.call(Hook::Derive)?;
        Ok(self.state.derive().unwrap())
    }
    fn apply(&mut self, parent: &mut usize, actions: Vec<u8>) -> Result<(), Hook> {
        // Model a fallible game transaction whose attempted batch has already
        // staged changes. The driver must stop, leaving rollback to its owner.
        self.state.apply(parent, actions).unwrap();
        self.call(Hook::Apply)
    }
    fn after_state_based(&mut self, parent: &mut usize) -> Result<AfterStateBased<Choice>, Hook> {
        self.call(Hook::Waiting)?;
        Ok(self.state.after_state_based(parent).unwrap())
    }
}

fn metered(
    state: &mut Metered,
    continuation: Continuation<usize>,
    rounds: usize,
    credit: &mut u64,
    price: u64,
) -> Result<crate::boundary::MeteredProgress<Metered>, Hook> {
    crate::boundary::advance_rules_with_budget(
        state,
        continuation,
        NonZeroUsize::new(rounds).unwrap(),
        credit,
        std::num::NonZeroU64::new(price).unwrap(),
    )
}

#[test]
fn boundary_credit_is_checked_before_any_hook_at_either_phase() {
    use crate::boundary::BudgetProgress;
    for phase in [Phase::StateBased, Phase::WaitingWork] {
        for available in [0, 1, u64::MAX - 1] {
            let mut credit = available;
            let mut state = Metered::default();
            let before = state.clone();
            assert_eq!(
                metered(&mut state, at(phase, 17), 5, &mut credit, u64::MAX),
                Ok(BudgetProgress::Yielded(at(phase, 17)))
            );
            assert_eq!(state, before);
            assert_eq!(credit, available);
        }
    }
    let mut credit = u64::MAX;
    let mut state = Metered {
        state: State {
            removed: 3,
            placed: 3,
            ..State::default()
        },
        ..Metered::default()
    };
    assert_eq!(
        metered(
            &mut state,
            at(Phase::StateBased, 6),
            1,
            &mut credit,
            u64::MAX
        ),
        Ok(BudgetProgress::Complete(at(Phase::WaitingWork, 6)))
    );
    assert_eq!(credit, 0);
    assert_eq!(state.calls, [Hook::Derive, Hook::Waiting]);
}

#[test]
fn boundary_round_limits_and_host_credit_have_distinct_stop_reasons() {
    use crate::boundary::BudgetProgress;
    // This fixture needs seven rounds: three applications, three placement
    // passes, then an empty derivation and empty pass to establish completion.
    for rounds in 1..=8 {
        for available in 0..=25 {
            let mut state = Metered::default();
            let mut credit = available;
            let result =
                metered(&mut state, at(Phase::StateBased, 0), rounds, &mut credit, 3).unwrap();
            let completed = rounds.min(usize::try_from(available / 3).unwrap()).min(7);
            assert_eq!(credit, available - u64::try_from(completed).unwrap() * 3);
            let mut expected = State::default();
            if completed == 0 {
                assert_eq!(result, BudgetProgress::Yielded(at(Phase::StateBased, 0)));
                assert!(state.calls.is_empty());
            } else {
                let previous = slice(&mut expected, at(Phase::StateBased, 0), completed);
                let expected_progress = match previous {
                    ChoiceProgress::Complete(continuation) => {
                        BudgetProgress::Complete(continuation)
                    }
                    ChoiceProgress::Yielded(continuation) if completed == rounds => {
                        BudgetProgress::RoundLimit(continuation)
                    }
                    ChoiceProgress::Yielded(continuation) => BudgetProgress::Yielded(continuation),
                    ChoiceProgress::Awaiting { .. } => panic!("no decisions"),
                };
                assert_eq!(result, expected_progress);
            }
            assert_eq!(state.state, expected);
        }
    }
}

#[test]
fn repeated_boundary_host_slices_preserve_causality_and_event_order() {
    use crate::boundary::BudgetProgress;
    let mut full = State::default();
    let expected = slice(&mut full, at(Phase::StateBased, 10), 8);
    for initial_credit in 0..=24 {
        for slice_credit in 3..=10 {
            let mut state = Metered::default();
            let mut continuation = at(Phase::StateBased, 10);
            let mut credit = initial_credit;
            let mut allowance = 8;
            let mut charged = 0;
            loop {
                let before = credit;
                let result = metered(&mut state, continuation, allowance, &mut credit, 3).unwrap();
                let spent = before - credit;
                assert_eq!(spent % 3, 0);
                charged += spent;
                allowance -= usize::try_from(spent / 3).unwrap();
                match result {
                    BudgetProgress::Complete(continuation) => {
                        assert_eq!(ChoiceProgress::Complete(continuation), expected);
                        break;
                    }
                    BudgetProgress::Yielded(next) => {
                        continuation = next;
                        state = state.clone();
                        credit = slice_credit;
                    }
                    BudgetProgress::RoundLimit(_) => panic!("allowance proves convergence"),
                    BudgetProgress::Awaiting { .. } => panic!("no decisions"),
                }
            }
            assert_eq!(charged, 21);
            assert_eq!(allowance, 1);
            assert_eq!(state.state, full);
        }
    }
}

#[test]
fn boundary_decisions_win_on_the_last_round_and_resume_the_retained_phase() {
    use crate::boundary::BudgetProgress;
    let mut state = Metered {
        state: State {
            choose_batch: true,
            choose_placement: true,
            ..State::default()
        },
        ..Metered::default()
    };
    let mut credit = 3;
    assert_eq!(
        metered(&mut state, at(Phase::StateBased, 0), 1, &mut credit, 3),
        Ok(BudgetProgress::Awaiting {
            continuation: at(Phase::StateBased, 0),
            choice: Choice::StateBased,
        })
    );
    assert_eq!(credit, 0);
    assert_eq!(state.calls, [Hook::Derive]);
    assert!(state.state.events.is_empty());
    state.state.choose_batch = false;
    credit = 6;
    assert_eq!(
        metered(&mut state, at(Phase::StateBased, 0), 2, &mut credit, 3),
        Ok(BudgetProgress::Awaiting {
            continuation: at(Phase::WaitingWork, 1),
            choice: Choice::Placement,
        })
    );
    assert_eq!(credit, 0);
    assert_eq!(state.state.events, [Event::Removed(1)]);
    state.state.choose_placement = false;
    state.calls.clear();
    assert_eq!(
        metered(&mut state, at(Phase::WaitingWork, 1), 1, &mut credit, 3),
        Ok(BudgetProgress::Yielded(at(Phase::WaitingWork, 1)))
    );
    assert!(state.calls.is_empty());
    credit = 3;
    assert_eq!(
        metered(&mut state, at(Phase::WaitingWork, 1), 1, &mut credit, 3),
        Ok(BudgetProgress::RoundLimit(at(Phase::StateBased, 2)))
    );
    assert_eq!(credit, 0);
    assert_eq!(state.calls, [Hook::Waiting]);
    assert_eq!(state.state.events, [Event::Removed(1), Event::Placed(1)]);
    credit = 15;
    assert_eq!(
        metered(&mut state, at(Phase::StateBased, 2), 5, &mut credit, 3),
        Ok(BudgetProgress::Complete(at(Phase::WaitingWork, 6)))
    );
    assert_eq!(credit, 0);
    let mut full = State::default();
    slice(&mut full, at(Phase::StateBased, 0), 7);
    assert_eq!(state.state, full);
}

#[test]
fn boundary_hook_failures_stop_after_the_charged_attempt() {
    for fail in [Hook::Derive, Hook::Apply, Hook::Waiting] {
        let mut state = Metered {
            fail: Some(fail),
            ..Metered::default()
        };
        let mut credit = 30;
        assert_eq!(
            metered(&mut state, at(Phase::StateBased, 0), 10, &mut credit, 3),
            Err(fail)
        );
        let (calls, remaining) = match fail {
            Hook::Derive => (vec![Hook::Derive], 27),
            Hook::Apply => (vec![Hook::Derive, Hook::Apply], 27),
            Hook::Waiting => (
                vec![Hook::Derive, Hook::Apply, Hook::Derive, Hook::Waiting],
                24,
            ),
        };
        assert_eq!(state.calls, calls);
        assert_eq!(credit, remaining);
        if fail == Hook::Apply {
            // The driver does not hide partial failed work or claim completion;
            // the owning transaction must roll it back, including spent credit.
            assert_eq!(state.state.events, [Event::Removed(1)]);
        }
    }
}

#[test]
fn boundary_credit_never_splits_a_simultaneous_batch() {
    use crate::boundary::{BudgetProgress, advance_rules_with_budget};
    struct BatchRules(Vec<u8>);
    impl Rules for BatchRules {
        type Action = u8;
        type Causality = usize;
        type Choice = ();
        type Error = ();
        fn derive(&mut self) -> Result<BatchDerivation<u8, ()>, ()> {
            Ok(BatchDerivation::Actions(if self.0.is_empty() {
                vec![1, 2, 3]
            } else {
                vec![]
            }))
        }
        fn apply(&mut self, parent: &mut usize, actions: Vec<u8>) -> Result<(), ()> {
            assert!(self.0.is_empty());
            assert_eq!(actions, [1, 2, 3]);
            self.0.extend(actions);
            *parent += 1;
            Ok(())
        }
        fn after_state_based(&mut self, _: &mut usize) -> Result<AfterStateBased<()>, ()> {
            assert_eq!(self.0, [1, 2, 3]);
            Ok(AfterStateBased::Complete)
        }
    }
    let mut rules = BatchRules(vec![]);
    let mut credit = 1;
    let limit = NonZeroUsize::new(2).unwrap();
    let price = std::num::NonZeroU64::new(1).unwrap();
    assert_eq!(
        advance_rules_with_budget(
            &mut rules,
            at(Phase::StateBased, 0),
            limit,
            &mut credit,
            price
        ),
        Ok(BudgetProgress::Yielded(at(Phase::StateBased, 1)))
    );
    assert_eq!(rules.0, [1, 2, 3]);
    assert_eq!(credit, 0);
    credit = 1;
    assert_eq!(
        advance_rules_with_budget(
            &mut rules,
            at(Phase::StateBased, 1),
            limit,
            &mut credit,
            price
        ),
        Ok(BudgetProgress::Complete(at(Phase::WaitingWork, 1)))
    );
    assert_eq!(rules.0, [1, 2, 3]);
    assert_eq!(credit, 0);
}
