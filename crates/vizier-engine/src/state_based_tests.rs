use std::num::NonZeroUsize;

use crate::state_based::{StateBasedProgress, advance};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct State {
    value: u64,
    events: Vec<(u64, u64)>,
}

fn run(budget: usize) -> (State, u64, usize) {
    let mut state = State::default();
    let mut parent = 0;
    let mut yields = 0;
    loop {
        let progress = advance(
            &mut state,
            parent,
            NonZeroUsize::new(budget).unwrap(),
            |state| {
                Ok::<_, ()>(
                    (state.value < 70)
                        .then_some(state.value + 1)
                        .into_iter()
                        .collect(),
                )
            },
            |state, parent, actions| {
                for value in actions {
                    state.events.push((*parent, value));
                    state.value = value;
                    *parent += 1;
                }
                Ok(())
            },
        )
        .unwrap();
        match progress {
            StateBasedProgress::Complete(parent) => return (state, parent, yields),
            StateBasedProgress::Yielded(next) => {
                parent = next;
                yields += 1;
                // The owned continuation and state can be retained together.
                state = state.clone();
            }
        }
    }
}

#[test]
fn budgets_preserve_batches_and_event_causality_across_resumption() {
    let (expected, parent, yields) = run(71);
    assert_eq!(parent, 70);
    assert_eq!(yields, 0);
    for budget in [1, 2, 7, 16, 69, 70, 128] {
        let (state, completed, yields) = run(budget);
        assert_eq!(state, expected);
        assert_eq!(completed, parent);
        assert_eq!(yields, 70 / budget);
    }
}

#[test]
fn a_batch_is_indivisible_and_the_final_empty_check_requires_budget() {
    let mut state = State::default();
    let mut checks = Vec::new();
    let progress = advance(
        &mut state,
        0,
        NonZeroUsize::new(1).unwrap(),
        |state| {
            checks.push(state.value);
            Ok::<_, ()>(vec![1, 2, 3])
        },
        |state, count, actions| {
            for value in actions {
                state.value = value;
            }
            *count += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(progress, StateBasedProgress::Yielded(1));
    assert_eq!(state.value, 3);
    assert_eq!(checks, [0]);
    let progress = advance(
        &mut state,
        1,
        NonZeroUsize::new(1).unwrap(),
        |state| {
            checks.push(state.value);
            Ok::<Vec<()>, ()>(vec![])
        },
        |_, _, _| panic!("an empty check cannot apply a batch"),
    )
    .unwrap();
    assert_eq!(progress, StateBasedProgress::Complete(1));
    assert_eq!(checks, [0, 3]);
}

#[test]
fn derivation_failure_does_not_apply_or_continue() {
    let mut state = State::default();
    let mut checks = 0;
    let result = advance(
        &mut state,
        (),
        NonZeroUsize::new(10).unwrap(),
        |_| {
            checks += 1;
            Err::<Vec<()>, _>("derive")
        },
        |_, (), _| panic!("a failed derivation cannot apply a batch"),
    );
    assert_eq!(result, Err("derive"));
    assert_eq!(checks, 1);
    assert_eq!(state, State::default());
}

#[test]
fn application_failure_stops_without_deriving_again() {
    let mut state = State::default();
    let mut checks = Vec::new();
    let result = advance(
        &mut state,
        (),
        NonZeroUsize::new(10).unwrap(),
        |state| {
            checks.push(state.value);
            Ok(vec![state.value + 1])
        },
        |state, (), actions| {
            state.value = actions[0];
            if state.value == 2 {
                Err("apply")
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(result, Err("apply"));
    assert_eq!(checks, [0, 1]);
    // Rollback belongs to the game's enclosing event transaction.
    assert_eq!(state.value, 2);
}

#[test]
fn a_choice_suspends_before_any_action_in_its_batch() {
    use crate::state_based::{BatchDerivation, ChoiceProgress, advance_with_choices};
    let mut state = (0_u8, false, Vec::new());
    let first = advance_with_choices(
        &mut state,
        7_u8,
        NonZeroUsize::new(5).unwrap(),
        |state| {
            Ok::<_, ()>(if state.0 == 0 {
                BatchDerivation::Actions(vec![1, 2])
            } else if !state.1 {
                BatchDerivation::Awaiting(vec![10, 20])
            } else if state.0 == 2 {
                BatchDerivation::Actions(vec![3, 4])
            } else {
                BatchDerivation::Actions(vec![])
            })
        },
        |state, continuation, actions| {
            *continuation += 1;
            state.0 = *actions.last().unwrap();
            state.2.push(actions);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        first,
        ChoiceProgress::Awaiting {
            continuation: 8,
            choice: vec![10, 20]
        }
    );
    assert_eq!(state.2, vec![vec![1, 2]]);
    state.1 = true;
    let complete = advance_with_choices(
        &mut state,
        8_u8,
        NonZeroUsize::new(2).unwrap(),
        |state| {
            Ok::<_, ()>(BatchDerivation::<_, ()>::Actions(if state.0 == 2 {
                vec![3, 4]
            } else {
                vec![]
            }))
        },
        |state, continuation, actions| {
            *continuation += 1;
            state.0 = *actions.last().unwrap();
            state.2.push(actions);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(complete, ChoiceProgress::Complete(9));
    assert_eq!(state.2, vec![vec![1, 2], vec![3, 4]]);
}
