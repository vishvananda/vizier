//! Contracts for a game's adapter to the shared zone-change planner.

use std::collections::BTreeSet;
use std::fmt::Debug;

use vizier_engine::transition::{
    ZoneChangeFailure, ZoneChangeRequest, ZoneChangeRules, ZoneSuccessor, ZoneTransition,
    propose_zone_changes,
};

/// Check deterministic planning, source membership and fresh, distinct successor
/// identities using a valid nonempty batch. Game tests additionally check snapshot
/// payloads and apply the plan through its reducer.
///
/// # Panics
/// Panics if the fixture is invalid or the adapter violates the contract.
pub fn check_zone_change_contract<S, C>(state: &S, context: &C, requests: &[S::Request])
where
    S: ZoneChangeRules<C>,
    S::Transition: Debug + PartialEq,
    S::Error: Debug + PartialEq,
{
    let first = requests.first().expect("nonempty contract fixture");
    let plan = propose_zone_changes(state, context, requests).expect("valid fixture");
    assert_eq!(
        propose_zone_changes(state, context, requests).expect("repeat planning"),
        plan,
        "planning must be deterministic and must not consume identities"
    );
    assert_eq!(Some(plan.game), state.object_game(first.object()));
    assert_eq!(plan.transitions.len(), requests.len());
    let mut successors = BTreeSet::new();
    for (transition, request) in plan.transitions.iter().zip(requests) {
        assert_eq!(transition.source().object, request.object());
        let source = transition.source();
        assert_eq!(source.game, plan.game);
        let (_, members) = state
            .membership(source.game, source.location)
            .expect("source membership");
        assert_eq!(
            members
                .iter()
                .filter(|&&object| object == source.object)
                .count(),
            1,
            "every source occurs exactly once in its original region"
        );
        for successor in transition.successors() {
            let destination = successor.destination();
            assert!(
                successors.insert(destination.object),
                "successors have distinct identities across the entire batch"
            );
            assert_eq!(
                state.object_game(destination.object),
                None,
                "a successor must not reuse any live identity"
            );
        }
    }
    assert_eq!(
        propose_zone_changes(state, context, &[]).unwrap_err(),
        ZoneChangeFailure::EmptyBatch.into()
    );
    assert_eq!(
        propose_zone_changes(state, context, &[first.clone(), first.clone()]).unwrap_err(),
        ZoneChangeFailure::DuplicateObject.into()
    );
}
