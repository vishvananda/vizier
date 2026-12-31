use vizier_core::{
    CheckedI64, DeterministicRng, EventSeq, MatchId, ObjectId, PlayerId, StateRevision,
};

use super::{
    CauseRef, CommittedEvent, DamageEvent, DamagePreventionResult, DamageRecipient,
    DamageSourceAssignment, EffectId, EventApplyError, EventProvenance, MagicEventKind, MagicState,
    ObjectReference, RandomOutcomeEvent, RegionRandomSelectionEvent, RuleTag, RulesSource,
    VisibilityScope,
};
use crate::{CardPack, MagicEngine};

#[path = "event_trigger_tests.rs"]
mod trigger_tests;

#[path = "event_journal_flow_tests.rs"]
mod flow_journal_tests;

fn new_state() -> MagicState {
    let match_id = MatchId([1; 16]);
    let rng = DeterministicRng::new(match_id, [2; 32], 0).snapshot();
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("two-player state")
}

fn life_event(state: &MagicState, before: i64, after: i64) -> CommittedEvent {
    CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(1)),
            cause: CauseRef::Rule(RuleTag(1)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::LifeChanged {
            game: state.root_game,
            player: PlayerId(1),
            before: CheckedI64::new(before),
            after: CheckedI64::new(after),
        },
    }
}

#[test]
fn disposable_transactions_preserve_event_and_commit_budgets_without_rollback() {
    use super::EventTransaction;

    for disposable in [false, true] {
        let mut state = new_state();
        let initial = state.clone();
        let event = life_event(&state, 20, 19);
        // Recoverable execution records the event-chain update as a third
        // mutation; disposable execution omits it. Both need a commit entry.
        let event_entries = if disposable { 2 } else { 3 };
        let mut transaction = if disposable {
            EventTransaction::new_disposable(&mut state, event_entries)
        } else {
            EventTransaction::new_production(&mut state, event_entries)
        };
        transaction.stage(&event).unwrap();
        assert_eq!(transaction.journal_entries(), event_entries);
        assert_eq!(transaction.commit(), Err(EventApplyError::JournalCapacity));
        if disposable {
            assert_eq!(
                state.active_instance().players[&PlayerId(1)].life,
                19.into()
            );
            assert_eq!(state.next_event.0, initial.next_event.0 + 1);
            assert_eq!(state.next_transaction, initial.next_transaction);
            assert_eq!(state.event_chain_hash, initial.event_chain_hash);
        } else {
            assert_eq!(state, initial);
        }
    }
}

#[test]
fn disposable_transactions_refuse_an_event_that_exhausts_the_cursor_budget() {
    use super::EventTransaction;

    let mut state = new_state();
    let event = life_event(&state, 20, 19);
    let mut transaction = EventTransaction::new_disposable(&mut state, 1);
    assert_eq!(
        transaction.stage(&event),
        Err(EventApplyError::JournalCapacity)
    );
    assert!(transaction.capacity_exceeded());
    assert_eq!(transaction.journal_entries(), 0);
    assert_eq!(transaction.commit(), Err(EventApplyError::JournalCapacity));
    // This state is disposable after failure; the refused cursor never advanced.
    assert_eq!(
        state.active_instance().players[&PlayerId(1)].life,
        19.into()
    );
    assert_eq!(state.next_event, event.sequence);
}

#[test]
fn opening_hand_events_enforce_transitions_and_rollback_a_later_reopen() {
    use super::{OpeningHandStatus, apply_committed_batch};
    let mut state = new_state();
    let initial = state.clone();
    let before = state.active_instance().players[&PlayerId(1)].opening_hand;
    let mut after = before;
    after.status = OpeningHandStatus::Kept;
    let mut keep = life_event(&state, 20, 20);
    keep.kind = MagicEventKind::OpeningHandChanged {
        game: state.active_game_id(),
        player: PlayerId(1),
        before,
        after,
    };
    let mut reopen = keep.clone();
    reopen.sequence.0 += 1;
    reopen.provenance.parent = Some(keep.sequence);
    reopen.kind = MagicEventKind::OpeningHandChanged {
        game: state.active_game_id(),
        player: PlayerId(1),
        before: after,
        after: before,
    };
    assert_eq!(
        apply_committed_batch(&mut state, &[keep.clone(), reopen]),
        Err(EventApplyError::Precondition)
    );
    assert_eq!(state, initial);
    apply_committed_batch(&mut state, &[keep]).unwrap();
    assert_eq!(
        state.active_instance().players[&PlayerId(1)].opening_hand,
        after
    );
    assert_ne!(state.canonical_hash(), initial.canonical_hash());
}

pub(super) fn state_with_damage_sources() -> (MagicState, [ObjectId; 2]) {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = MagicEngine::new(
        MatchId([3; 16]),
        [4; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let sources = engine
        .state
        .objects()
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    (engine.state, [sources[0], sources[1]])
}

fn damage_event(
    state: &MagicState,
    source: ObjectId,
    recipients: Vec<DamageRecipient>,
) -> CommittedEvent {
    CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Object(ObjectReference::Live(source)),
            cause: CauseRef::Rule(RuleTag(2)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients,
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        }),
    }
}

#[test]
fn random_region_selection_replays_and_rejects_corrupt_rng_transcripts() {
    let (initial, _) = state_with_damage_sources();
    let (region, candidates) = initial
        .instances
        .get(initial.root_game)
        .expect("root game")
        .regions
        .iter()
        .find_map(|(region, state)| {
            (!state.loose_objects.is_empty()).then(|| (region, state.loose_objects.clone()))
        })
        .expect("nonempty region");
    let mut rng = DeterministicRng::from_snapshot(initial.rng);
    let draw = rng
        .uniform_index(u64::try_from(candidates.len()).expect("candidate count"))
        .expect("selection draw");
    let selected = vec![candidates[usize::try_from(draw.result).expect("selection index")]];
    let event = CommittedEvent {
        sequence: initial.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(701)),
            cause: CauseRef::Rule(RuleTag(701)),
            parent: None,
            transaction: initial.next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind: MagicEventKind::RegionRandomSelection(Box::new(RegionRandomSelectionEvent {
            game: initial.root_game,
            region,
            candidates: candidates.to_vec(),
            selected,
            rng_before: initial.rng,
            rng_after: rng.snapshot(),
            draws: vec![draw],
        })),
    };
    let mut direct = initial.clone();
    let mut replay = initial.clone();

    super::apply_committed_event(&mut direct, &event).expect("direct selection");
    super::apply_committed_event(&mut replay, &event).expect("replayed selection");
    assert_eq!(direct, replay);
    assert_eq!(direct.rng, rng.snapshot());

    let mut corrupt = event;
    let MagicEventKind::RegionRandomSelection(selection) = &mut corrupt.kind else {
        panic!("selection event")
    };
    selection.draws[0].result ^= 1;
    let mut rejected = initial;
    assert_eq!(
        super::apply_committed_event(&mut rejected, &corrupt),
        Err(EventApplyError::InvalidRandomSelection)
    );
}

#[test]
fn random_binary_outcome_replays_and_rejects_empty_or_corrupt_transcripts() {
    let initial = new_state();
    let mut rng = DeterministicRng::from_snapshot(initial.rng);
    let draw = rng.uniform_index(2).expect("binary draw");
    let event = CommittedEvent {
        sequence: initial.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(702)),
            cause: CauseRef::Rule(RuleTag(702)),
            parent: None,
            transaction: initial.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::RandomOutcome(Box::new(RandomOutcomeEvent {
            game: initial.root_game,
            rng_before: initial.rng,
            rng_after: rng.snapshot(),
            draw,
        })),
    };
    let mut direct = initial.clone();
    let mut replay = initial.clone();
    super::apply_committed_event(&mut direct, &event).expect("direct binary outcome");
    super::apply_committed_event(&mut replay, &event).expect("replayed binary outcome");
    assert_eq!(direct, replay);
    assert_eq!(direct.rng, rng.snapshot());

    for corrupt in [
        {
            let mut event = event.clone();
            let MagicEventKind::RandomOutcome(outcome) = &mut event.kind else {
                unreachable!()
            };
            outcome.draw.domain = 0;
            event
        },
        {
            let mut event = event.clone();
            let MagicEventKind::RandomOutcome(outcome) = &mut event.kind else {
                unreachable!()
            };
            outcome.draw.result ^= 1;
            event
        },
    ] {
        let mut rejected = initial.clone();
        assert_eq!(
            super::apply_committed_event(&mut rejected, &corrupt),
            Err(EventApplyError::InvalidRandomOutcome)
        );
    }
}

#[test]
fn committed_event_advances_hash_and_replays() {
    let initial = new_state();
    let event = life_event(&initial, 20, 17);
    let mut direct = initial.clone();
    let mut replay = initial;

    super::apply_committed_event(&mut direct, &event).expect("direct event");
    super::apply_committed_event(&mut replay, &event).expect("replayed event");

    assert_eq!(direct, replay);
    assert_eq!(direct.revision, StateRevision(1));
    assert_eq!(direct.next_event, EventSeq(2));
    assert_ne!(direct.event_chain_hash, vizier_core::Hash256::ZERO);
    assert_eq!(
        direct.event_chain_hash.0,
        [
            50, 239, 72, 226, 206, 208, 123, 165, 7, 41, 118, 44, 240, 137, 129, 148, 195, 34, 94,
            3, 131, 25, 92, 88, 16, 82, 56, 207, 56, 153, 43, 93,
        ]
    );
    assert_eq!(
        direct
            .instances
            .get(direct.root_game)
            .expect("game")
            .players[&PlayerId(1)]
            .life,
        CheckedI64::new(17)
    );
}

#[test]
fn room_unlock_event_hash_commits_actor_and_both_door_states() {
    use super::{
        DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, Timestamp,
        TypedValue,
    };
    let state = new_state();
    let designation = |value| DesignationState {
        id: DesignationOccurrenceId(1),
        kind: DesignationKindId(19),
        slot: 0,
        value: TypedValue::Integer(CheckedI64::new(value)),
        source: RulesSource::Rule(RuleTag(709_005)),
        created_at: Timestamp(3),
        duration: Duration::Permanent,
    };
    let mut event = life_event(&state, 20, 17);
    event.kind = MagicEventKind::RoomDoorsUnlocked {
        game: state.root_game,
        room: ObjectId::from_parts(41, 4),
        player: PlayerId(1),
        before: vec![designation(1)],
        after: vec![designation(3)],
    };
    let baseline = super::event_hash::hash_event_for_test(&event);
    for changed_kind in [
        MagicEventKind::RoomDoorsUnlocked {
            game: state.root_game,
            room: ObjectId::from_parts(41, 4),
            player: PlayerId(2),
            before: vec![designation(1)],
            after: vec![designation(3)],
        },
        MagicEventKind::RoomDoorsUnlocked {
            game: state.root_game,
            room: ObjectId::from_parts(41, 4),
            player: PlayerId(1),
            before: vec![designation(2)],
            after: vec![designation(3)],
        },
        MagicEventKind::RoomDoorsUnlocked {
            game: state.root_game,
            room: ObjectId::from_parts(41, 4),
            player: PlayerId(1),
            before: vec![designation(1)],
            after: vec![designation(2)],
        },
    ] {
        event.kind = changed_kind;
        assert_ne!(baseline, super::event_hash::hash_event_for_test(&event));
    }
}

#[test]
fn canonical_event_envelope_commits_every_field() {
    let state = new_state();
    let event = life_event(&state, 20, 17);
    let baseline = super::event_hash::hash_event_for_test(&event);

    let mut changed_source = event.clone();
    changed_source.provenance.source = RulesSource::Rule(RuleTag(2));
    assert_ne!(
        baseline,
        super::event_hash::hash_event_for_test(&changed_source)
    );
    let mut changed_cause = event.clone();
    changed_cause.provenance.cause = CauseRef::Rule(RuleTag(2));
    assert_ne!(
        baseline,
        super::event_hash::hash_event_for_test(&changed_cause)
    );
    let mut changed_parent = event.clone();
    changed_parent.provenance.parent = Some(EventSeq(99));
    assert_ne!(
        baseline,
        super::event_hash::hash_event_for_test(&changed_parent)
    );
    let mut changed_payload = event.clone();
    let MagicEventKind::LifeChanged { after, .. } = &mut changed_payload.kind else {
        panic!("life event");
    };
    *after = CheckedI64::new(16);
    assert_ne!(
        baseline,
        super::event_hash::hash_event_for_test(&changed_payload)
    );
    let mut changed_visibility = event;
    changed_visibility.visibility = VisibilityScope::Players(vec![PlayerId(1)]);
    assert_ne!(
        baseline,
        super::event_hash::hash_event_for_test(&changed_visibility)
    );
    assert_eq!(
        baseline.0,
        [
            63, 82, 167, 169, 232, 208, 241, 241, 146, 56, 116, 58, 74, 145, 103, 39, 141, 155, 59,
            15, 28, 198, 242, 86, 142, 26, 160, 66, 172, 102, 18, 90,
        ]
    );
}

#[test]
fn event_chain_commits_provenance_even_when_rules_result_matches() {
    let initial = new_state();
    let event = life_event(&initial, 20, 17);
    let mut changed = event.clone();
    changed.provenance.source = RulesSource::Rule(RuleTag(2));
    let mut first = initial.clone();
    let mut second = initial;

    super::apply_committed_event(&mut first, &event).expect("first event");
    super::apply_committed_event(&mut second, &changed).expect("changed provenance event");

    assert_eq!(
        first.instances.get(first.root_game).expect("game").players[&PlayerId(1)].life,
        second
            .instances
            .get(second.root_game)
            .expect("game")
            .players[&PlayerId(1)]
            .life
    );
    assert_ne!(first.event_chain_hash, second.event_chain_hash);
}

#[test]
fn damage_event_preserves_source_and_applies_recipients_simultaneously() {
    let (mut state, sources) = state_with_damage_sources();
    let event = damage_event(
        &state,
        sources[0],
        vec![
            DamageRecipient::Player {
                game: state.root_game,
                player: PlayerId(1),
                amount: CheckedI64::new(3),
            },
            DamageRecipient::Player {
                game: state.root_game,
                player: PlayerId(2),
                amount: CheckedI64::new(4),
            },
        ],
    );
    let baseline_hash = super::event_hash::hash_event_for_test(&event);
    let mut changed_source = event.clone();
    let MagicEventKind::DamageDealt(damage) = &mut changed_source.kind else {
        panic!("damage event");
    };
    damage.assignments[0].source = ObjectReference::Live(sources[1]);
    assert_ne!(
        baseline_hash,
        super::event_hash::hash_event_for_test(&changed_source)
    );

    super::apply_committed_event(&mut state, &event).expect("damage event");

    let players = &state.instances.get(state.root_game).expect("game").players;
    assert_eq!(players[&PlayerId(1)].life, CheckedI64::new(17));
    assert_eq!(players[&PlayerId(2)].life, CheckedI64::new(16));
}

#[test]
fn fully_prevented_damage_requires_a_consistent_shield_trace() {
    let (mut state, sources) = state_with_damage_sources();
    let before = state.clone();
    let mut event = damage_event(&state, sources[0], Vec::new());
    let MagicEventKind::DamageDealt(damage) = &mut event.kind else {
        panic!("damage event");
    };
    damage.assignments.clear();
    damage
        .prevention
        .push(super::DamagePrevention::Shield(DamagePreventionResult {
            effect: EffectId::from_parts(1, 1),
            prevented: CheckedI64::new(3),
            shield_before: CheckedI64::new(3),
            shield_after: CheckedI64::ZERO,
        }));

    super::apply_committed_event(&mut state, &event).expect("fully prevented damage");
    assert_eq!(
        state.instances.get(state.root_game).expect("game").players,
        before
            .instances
            .get(before.root_game)
            .expect("game")
            .players
    );

    let mut invalid_state = before.clone();
    let MagicEventKind::DamageDealt(damage) = &mut event.kind else {
        panic!("damage event");
    };
    let super::DamagePrevention::Shield(result) = &mut damage.prevention[0] else {
        panic!("shield consumption");
    };
    result.prevented = CheckedI64::new(2);
    assert_eq!(
        super::apply_committed_event(&mut invalid_state, &event),
        Err(EventApplyError::InvalidDamage)
    );
    assert_eq!(invalid_state, before);
}

#[test]
fn invalid_damage_recipient_rolls_back_all_recipients() {
    let (mut state, sources) = state_with_damage_sources();
    let before = state.clone();
    let event = damage_event(
        &state,
        sources[0],
        vec![
            DamageRecipient::Player {
                game: state.root_game,
                player: PlayerId(1),
                amount: CheckedI64::new(3),
            },
            DamageRecipient::Player {
                game: state.root_game,
                player: PlayerId(99),
                amount: CheckedI64::new(4),
            },
        ],
    );

    assert_eq!(
        super::apply_committed_event(&mut state, &event),
        Err(EventApplyError::UnknownPlayer)
    );
    assert_eq!(state, before);
}

#[test]
fn failed_event_does_not_mutate_state() {
    let mut state = new_state();
    let before = state.clone();
    let event = life_event(&state, 19, 17);

    assert_eq!(
        super::apply_committed_event(&mut state, &event),
        Err(EventApplyError::Precondition)
    );
    assert_eq!(state, before);
}

#[test]
fn invalid_event_visibility_does_not_mutate_state() {
    let mut state = new_state();
    let before = state.clone();
    let mut event = life_event(&state, 20, 17);
    event.visibility = VisibilityScope::Players(vec![PlayerId(2), PlayerId(1)]);

    assert_eq!(
        super::apply_committed_event(&mut state, &event),
        Err(EventApplyError::InvalidVisibility)
    );
    assert_eq!(state, before);
}

#[test]
fn command_batch_advances_public_cursors_once() {
    let mut state = new_state();
    let first = life_event(&state, 20, 19);
    let mut second = life_event(&state, 19, 17);
    second.sequence = EventSeq(first.sequence.0 + 1);
    second.provenance.parent = Some(first.sequence);

    super::apply_committed_batch(&mut state, &[first, second]).expect("committed batch");

    assert_eq!(state.revision, StateRevision(1));
    assert_eq!(state.next_transaction, super::TransactionId(2));
    assert_eq!(state.next_event, EventSeq(3));
    assert_eq!(
        state
            .instances
            .get(state.root_game)
            .expect("root game")
            .players[&PlayerId(1)]
            .life,
        CheckedI64::new(17)
    );
}

#[test]
fn later_event_failure_rolls_back_complete_batch() {
    let mut state = new_state();
    let before = state.clone();
    let first = life_event(&state, 20, 19);
    let mut second = life_event(&state, 18, 17);
    second.sequence = EventSeq(first.sequence.0 + 1);
    second.provenance.parent = Some(first.sequence);

    assert_eq!(
        super::apply_committed_batch(&mut state, &[first, second]),
        Err(EventApplyError::Precondition)
    );
    assert_eq!(state, before);
}

#[test]
fn cursor_failure_rolls_back_mutation_and_hash_state() {
    let mut state = new_state();
    state.revision = StateRevision(u64::MAX);
    let before = state.clone();
    let event = life_event(&state, 20, 17);

    assert_eq!(
        super::apply_committed_event(&mut state, &event),
        Err(EventApplyError::CursorOverflow)
    );
    assert_eq!(state, before);
}
