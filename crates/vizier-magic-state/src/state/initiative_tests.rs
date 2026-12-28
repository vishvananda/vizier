use super::{
    InitiativeError, MagicEventKind, MagicState, PlayerId, PlayerParticipation, RULE, RulesSource,
    TypedValue, holder, plan_take,
};
use crate::state::{
    CauseRef, CommittedEvent, EventProvenance, VisibilityScope, apply_committed_event,
};
use vizier_core::{DeterministicRng, MatchId};

fn state() -> MagicState {
    let id = MatchId([1; 16]);
    MagicState::new_two_player(
        id,
        [PlayerId(1), PlayerId(2)],
        DeterministicRng::new(id, [2; 32], 0).snapshot(),
    )
    .unwrap()
}

fn apply(state: &mut MagicState, changes: Vec<MagicEventKind>) {
    for kind in changes {
        let event = CommittedEvent {
            sequence: state.next_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RULE),
                cause: CauseRef::Rule(RULE),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind,
        };
        apply_committed_event(state, &event).unwrap();
    }
}

pub fn acquisition_transfer_and_retaking_use_replayable_player_designations() {
    let mut state = state();
    let initial = state.clone();
    assert_eq!(holder(&state), Ok(None));
    let plan = plan_take(&state, PlayerId(1)).unwrap();
    assert_eq!(state, initial);
    assert_eq!(plan.taken_by, PlayerId(1));
    assert_eq!(plan.holder_changes.len(), 1);
    apply(&mut state, plan.holder_changes);
    assert_eq!(holder(&state), Ok(Some(PlayerId(1))));
    assert_ne!(state.canonical_hash(), initial.canonical_hash());
    let retained = state.clone();
    let plan = plan_take(&state, PlayerId(1)).unwrap();
    assert!(plan.holder_changes.is_empty());
    assert_eq!(plan.taken_by, PlayerId(1));
    assert_eq!(state, retained);
    let plan = plan_take(&state, PlayerId(2)).unwrap();
    assert_eq!(plan.holder_changes.len(), 2);
    assert_eq!(plan.taken_by, PlayerId(2));
    apply(&mut state, plan.holder_changes);
    assert_eq!(holder(&state), Ok(Some(PlayerId(2))));
    assert!(
        state.active_instance().players[&PlayerId(1)]
            .designations
            .is_empty()
    );
    assert_eq!(
        MagicState::from_serialization_record(state.serialization_record()),
        state
    );
}

pub fn unrelated_designations_survive_both_sides_of_a_transfer() {
    let mut state = state();
    let plan = plan_take(&state, PlayerId(1)).unwrap();
    apply(&mut state, plan.holder_changes);
    let mut unrelated = state.active_instance().players[&PlayerId(1)].designations[0].clone();
    unrelated.kind = super::super::CITYS_BLESSING_DESIGNATION;
    unrelated.id.0 += 10;
    for player in [PlayerId(1), PlayerId(2)] {
        state
            .instances
            .get_mut(state.active_game_id())
            .unwrap()
            .players
            .get_mut(&player)
            .unwrap()
            .designations
            .push(unrelated.clone());
    }
    let plan = plan_take(&state, PlayerId(2)).unwrap();
    apply(&mut state, plan.holder_changes);
    for player in [PlayerId(1), PlayerId(2)] {
        assert!(
            state.active_instance().players[&player]
                .designations
                .contains(&unrelated)
        );
    }
    assert_eq!(holder(&state), Ok(Some(PlayerId(2))));
}

pub fn absent_and_departed_players_cannot_take_the_initiative() {
    let mut state = state();
    assert_eq!(plan_take(&state, PlayerId(3)), Err(InitiativeError::Player));
    let sequence = state.next_event;
    state
        .instances
        .get_mut(state.active_game_id())
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .participation = PlayerParticipation::Left { event: sequence };
    let before = state.clone();
    assert_eq!(plan_take(&state, PlayerId(2)), Err(InitiativeError::Player));
    assert_eq!(state, before);
}

pub fn duplicate_or_malformed_holder_records_are_refused_without_changes() {
    let mut state = state();
    let plan = plan_take(&state, PlayerId(1)).unwrap();
    apply(&mut state, plan.holder_changes);
    let mut designation = state.active_instance().players[&PlayerId(1)].designations[0].clone();
    designation.value = TypedValue::Bool(false);
    let game = state.active_game_id();
    state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .designations[0] = designation.clone();
    assert_eq!(holder(&state), Err(InitiativeError::Designation));
    designation.value = TypedValue::Bool(true);
    state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .designations[0] = designation.clone();
    state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .designations
        .push(designation);
    let before = state.clone();
    assert_eq!(
        plan_take(&state, PlayerId(2)),
        Err(InitiativeError::Designation)
    );
    assert_eq!(state, before);
}

#[test]
fn initiative_and_monarch_retain_independent_holders() {
    let mut state = state();
    let plan = plan_take(&state, PlayerId(1)).unwrap();
    apply(&mut state, plan.holder_changes);
    let mut monarch = state.active_instance().players[&PlayerId(1)].designations[0].clone();
    monarch.kind = super::super::MONARCH_DESIGNATION;
    monarch.source = RulesSource::Rule(super::RuleTag(725));
    monarch.id.0 += 10;
    let game = state.active_game_id();
    state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .designations
        .push(monarch.clone());
    let plan = plan_take(&state, PlayerId(2)).unwrap();
    apply(&mut state, plan.holder_changes);
    assert_eq!(holder(&state), Ok(Some(PlayerId(2))));
    assert_eq!(
        state.active_instance().players[&PlayerId(1)].designations,
        [monarch]
    );
    let restored = MagicState::from_serialization_record(state.serialization_record());
    assert_eq!(restored, state);
    assert_eq!(holder(&restored), Ok(Some(PlayerId(2))));
}
