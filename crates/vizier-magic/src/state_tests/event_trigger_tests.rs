use std::collections::VecDeque;

use super::{CommittedEvent, EventSeq, MagicEventKind, MagicState, ObjectReference, PlayerId};
use crate::state::{EventTransaction, PendingTrigger, TriggerId, apply_committed_event};

fn queued(state: &MagicState, ids: &[u64]) -> VecDeque<PendingTrigger> {
    let source = state.objects().iter().next().expect("source").0;
    ids.iter()
        .map(|id| PendingTrigger {
            origin: crate::state::PendingTriggerOrigin::Card {
                ability: vizier_content_magic::AbilityDefId::from_index(0),
                program: vizier_content_magic::ProgramId::from_index(0),
                source: ObjectReference::Live(source),
            },
            id: TriggerId(*id),

            placement: crate::state::TriggerPlacement::Ready,

            controller: PlayerId(1),
            caused_by: EventSeq(0),
            captured: Vec::new(),
        })
        .collect()
}

fn queue_event(state: &MagicState, after: VecDeque<PendingTrigger>) -> CommittedEvent {
    let (flow, value) = state.root_instance().flows.iter().next().expect("flow");
    let mut event = super::life_event(state, 20, 20);
    event.kind = MagicEventKind::PendingTriggersChanged {
        game: state.root_game,
        flow,
        before: value.pending_triggers.clone(),
        after,
    };
    event
}

#[test]
fn pending_trigger_identities_survive_reordering_and_retirement() {
    crate::state::dungeon::tests::assert_dungeon_contract();
    let (dungeon_state, dungeon_sources) = super::state_with_damage_sources();
    crate::state::dungeon_progress::tests::assert_replay_contract(
        dungeon_state,
        dungeon_sources[0],
    );
    let (mut state, _) = super::state_with_damage_sources();
    let initial = state.clone();
    let objects = state.objects().snapshot();
    let first = queue_event(&state, queued(&state, &[1, 2]));
    apply_committed_event(&mut state, &first).expect("queue insertion");
    assert_eq!(state.next_trigger, TriggerId(3));
    assert_eq!(
        state.objects().snapshot(),
        objects,
        "queuing allocates no stack objects"
    );

    let reordered = queue_event(&state, queued(&state, &[2, 1]));
    apply_committed_event(&mut state, &reordered).expect("controller order");
    assert_eq!(state.next_trigger, TriggerId(3));
    let restored = MagicState::from_serialization_record(state.serialization_record());
    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());

    let removed = queue_event(&state, VecDeque::new());
    apply_committed_event(&mut state, &removed).expect("queue drain");
    let next = queue_event(&state, queued(&state, &[3]));
    apply_committed_event(&mut state, &next).expect("fresh trigger after retirement");
    assert_eq!(state.next_trigger, TriggerId(4));

    let mut replayed = initial;
    let mut incremental = crate::state::IncrementalStateHash::from_state(&replayed);
    for event in [first, reordered, removed, next] {
        apply_committed_event(&mut replayed, &event).expect("event replay");
        incremental.refresh_after_batch(&replayed, std::slice::from_ref(&event));
        assert_eq!(incremental.root(), replayed.canonical_hash());
    }
    assert_eq!(replayed, state);
    assert_eq!(replayed.canonical_hash(), state.canonical_hash());
}

#[test]
fn pending_trigger_allocations_reject_duplicates_gaps_and_reuse() {
    let (mut state, _) = super::state_with_damage_sources();
    for ids in [&[0][..], &[2], &[1, 1], &[1, 3]] {
        let before = state.clone();
        let event = queue_event(&state, queued(&state, ids));
        assert!(apply_committed_event(&mut state, &event).is_err());
        assert_eq!(state, before);
    }
    let insertion = queue_event(&state, queued(&state, &[1]));
    apply_committed_event(&mut state, &insertion).expect("first allocation");
    let before = state.clone();
    let mut changed = queued(&state, &[1]);
    changed[0].controller = PlayerId(2);
    assert!(apply_committed_event(&mut state, &queue_event(&before, changed)).is_err());
    assert_eq!(
        state, before,
        "reordering cannot replace the trigger's facts"
    );
    let mut changed_program = queued(&state, &[1]);
    if let crate::state::PendingTriggerOrigin::Card { program, .. } = &mut changed_program[0].origin
    {
        *program = vizier_content_magic::ProgramId::from_index(1);
    }
    assert!(apply_committed_event(&mut state, &queue_event(&before, changed_program)).is_err());
    assert_eq!(state, before, "reordering cannot select another program");
    let removal = queue_event(&state, VecDeque::new());
    apply_committed_event(&mut state, &removal).expect("remove");
    let before = state.clone();
    let reused = queue_event(&state, queued(&state, &[1]));
    assert!(apply_committed_event(&mut state, &reused).is_err());
    assert_eq!(state, before);
}

#[test]
fn failed_trigger_transaction_restores_queue_and_identity_cursor() {
    let (mut state, _) = super::state_with_damage_sources();
    let before = state.clone();
    let insertion = queue_event(&state, queued(&state, &[1, 2]));
    {
        let mut transaction = EventTransaction::new(&mut state, 12);
        transaction
            .stage(&insertion)
            .expect("stage trigger allocation");
        assert_eq!(transaction.state().next_trigger, TriggerId(3));
        let invalid = super::life_event(transaction.state(), 99, 20);
        assert!(transaction.stage(&invalid).is_err());
    }
    assert_eq!(state, before);
    assert_eq!(state.canonical_hash(), before.canonical_hash());
}
