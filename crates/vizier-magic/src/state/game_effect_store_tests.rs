use super::*;

fn effect(state: &MagicState, game: GameInstanceId) -> EffectState {
    EffectState {
        id: state.effects().next_ids(1).unwrap()[0],
        game,
        flow: None,
        source: RulesSource::Rule(RuleTag(729)),
        controller: Some(PlayerId(1)),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::LifeChange,
            predicate: None,
            priority: ReplacementClassId(1),
            remaining: Some(1_i64.into()),
        }),
        captured: Vec::new(),
    }
}

fn with_failure(state: &MagicState, mut batch: Vec<CommittedEvent>) -> Vec<CommittedEvent> {
    let mut failure = events(
        state,
        vec![MagicEventKind::LifeChanged {
            game: state.root_game,
            player: PlayerId(1),
            before: 999_i64.into(),
            after: 0_i64.into(),
        }],
    );
    failure[0].sequence = EventSeq(batch.last().unwrap().sequence.0 + 1);
    batch.extend(failure);
    batch
}

#[test]
fn effect_id_planning_tracks_interleaved_removals_and_insertions() {
    let (mut state, _) = crate::state::event_tests::state_with_damage_sources();
    for _ in 0..2 {
        let value = effect(&state, state.root_game);
        let batch = events(&state, vec![MagicEventKind::EffectCreated(Box::new(value))]);
        apply_committed_batch(&mut state, &batch).unwrap();
    }
    let original = state.clone();
    let values = state
        .effects()
        .iter()
        .map(|(_, value)| value.clone())
        .collect::<Vec<_>>();
    assert_eq!(values.len(), 2);
    assert!(
        state
            .effects()
            .next_id_after_events(std::iter::empty(), 2)
            .is_err()
    );
    let mut changes = Vec::new();
    for before in &values {
        changes.push(MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before.clone()),
        });
        let next = state
            .effects()
            .next_id_after_events(changes.iter(), 2)
            .unwrap();
        assert_eq!(next.slot, before.id.slot);
        assert_eq!(next.generation, before.id.generation + 1);
        let mut created = before.clone();
        created.id = next;
        changes.push(MagicEventKind::EffectCreated(Box::new(created)));
    }
    let predicted = state
        .effects()
        .next_id_after_events(changes.iter(), 3)
        .unwrap();
    assert_eq!(state, original, "planning cannot mutate the live allocator");
    let batch = events(&state, changes.clone());
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_eq!(
        state.effects().next_ids_with_limit(1, 3).unwrap(),
        vec![predicted]
    );
    changes.push(MagicEventKind::EffectRemoved {
        effect: values[0].id,
        before: Box::new(values[0].clone()),
    });
    assert!(
        original
            .effects()
            .next_id_after_events(changes.iter(), 3)
            .is_err(),
        "stale removal"
    );
    assert!(
        original
            .effects()
            .next_id_after_events(
                [MagicEventKind::EffectCreated(Box::new(values[0].clone()))].iter(),
                3
            )
            .is_err(),
        "wrong insertion identity"
    );
}

#[test]
fn effect_payloads_are_scoped_and_keep_flat_hash_and_restore_order() {
    let (mut state, _) = crate::state::event_tests::state_with_damage_sources();
    let parent = state.active_flow_address();
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).unwrap();
    let mut ids = Vec::new();
    for game in [parent.game, child.game, parent.game, child.game] {
        let value = effect(&state, game);
        ids.push(value.id);
        let batch = events(&state, vec![MagicEventKind::EffectCreated(Box::new(value))]);
        apply_committed_batch(&mut state, &batch).unwrap();
    }
    for id in [ids[0], ids[1]] {
        let before = state.effects().get(id).unwrap().clone();
        let batch = events(
            &state,
            vec![MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(before),
            }],
        );
        apply_committed_batch(&mut state, &batch).unwrap();
    }
    let replacement = effect(&state, child.game);
    assert_eq!(replacement.id.slot, ids[1].slot);
    let replacement_id = replacement.id;
    let batch = events(
        &state,
        vec![MagicEventKind::EffectCreated(Box::new(replacement))],
    );
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_eq!(
        state.active_effects().map(|(id, _)| id).collect::<Vec<_>>(),
        vec![replacement_id, ids[3]]
    );
    let parent_context = state.flow_context(parent).unwrap();
    let child_context = state.flow_context(child).unwrap();
    assert_eq!(
        parent_context
            .effects()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![ids[2]]
    );
    assert!(parent_context.effect(replacement_id).is_none());
    assert!(child_context.effect(ids[2]).is_none());
    assert!(child_context.effect(ids[1]).is_none());
    assert_eq!(
        child_context.effect(replacement_id).unwrap().game,
        child.game
    );
    assert_flat_restore(&state);
    let flat =
        GenerationalArena::<EffectKey, _>::from_snapshot(state.effects().snapshot()).unwrap();
    let mut old = vizier_core::CanonicalHasher::new(b"effect-storage-proof");
    let mut new = vizier_core::CanonicalHasher::new(b"effect-storage-proof");
    crate::state::hash::hash_generational_arena(
        &mut old,
        &flat,
        crate::state::hash_entity::hash_effect,
    );
    crate::state::hash::hash_generational_slots(
        &mut new,
        state.effects().slots(),
        state.effect_directory.free_stack(),
        crate::state::hash_entity::hash_effect,
    );
    assert_eq!(old.finish(), new.finish());
    state
        .effect_directory
        .get_mut(replacement_id)
        .unwrap()
        .position = usize::MAX;
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .effect(replacement_id)
            .is_none()
    );
    assert_eq!(state.validate(), Err(StateValidationError::InvalidEffect));
}

#[test]
fn effect_undo_survives_runtime_retirement_and_slot_reuse() {
    let (mut state, _) = crate::state::event_tests::state_with_damage_sources();
    let initial = state.clone();
    let parent = state.active_flow_address();
    let mut batches = Vec::new();
    let root = effect(&state, parent.game);
    let root_id = root.id;
    let batch = events(&state, vec![MagicEventKind::EffectCreated(Box::new(root))]);
    apply_recorded(&mut state, &mut batches, batch);
    let (begin, child) = child_events(&state);
    apply_recorded(&mut state, &mut batches, begin);
    let child_effect = effect(&state, child.game);
    let child_id = child_effect.id;
    let batch = events(
        &state,
        vec![MagicEventKind::EffectCreated(Box::new(
            child_effect.clone(),
        ))],
    );
    apply_recorded(&mut state, &mut batches, batch);
    assert_effect_rollback(&mut state, &child_effect);
    let complete = events(
        &state,
        vec![MagicEventKind::GameInstanceStatusChanged {
            game: child.game,
            before: GameInstanceStatus::Running,
            after: GameInstanceStatus::Complete {
                event: state.next_event,
                outcomes: [PlayerId(1), PlayerId(2)]
                    .map(|player| PlayerOutcome {
                        player,
                        result: WinLossDraw::Draw,
                    })
                    .to_vec(),
                reason: EndReason::Rule(RuleTag(729)),
            },
        }],
    );
    apply_recorded(&mut state, &mut batches, complete);
    let before = state.clone();
    let premature = retirement_events(&state);
    assert!(apply_committed_batch(&mut state, &premature).is_err());
    assert_eq!(
        state, before,
        "retirement cannot discard a live effect's identity"
    );
    let mut retire = events(
        &state,
        vec![MagicEventKind::EffectRemoved {
            effect: child_id,
            before: Box::new(child_effect),
        }],
    );
    let mut planning = state.clone();
    apply_committed_batch(&mut planning, &retire).unwrap();
    retire.extend(retirement_events(&planning));
    for event in &mut retire {
        event.provenance.transaction = state.next_transaction;
    }
    let invalid = with_failure(&state, retire.clone());
    assert!(apply_committed_batch(&mut state, &invalid).is_err());
    assert_eq!(
        state, before,
        "restore runtime before replaying the effect allocator inverse"
    );
    assert_flat_restore(&state);
    apply_recorded(&mut state, &mut batches, retire);
    assert!(state.instances.runtime(child.game).is_none());
    assert!(state.effects().get(child_id).is_none());
    assert!(state.effects().get(root_id).is_some());
    let invalid_owner = effect(&state, child.game);
    let before = state.clone();
    assert!(state.effects_mut().insert(invalid_owner).is_err());
    assert_eq!(
        state, before,
        "retired-owner rejection must not allocate an ID"
    );
    let reused = effect(&state, parent.game);
    assert_eq!(reused.id.slot, child_id.slot);
    assert_eq!(reused.id.generation, child_id.generation + 1);
    let batch = events(
        &state,
        vec![MagicEventKind::EffectCreated(Box::new(reused))],
    );
    apply_recorded(&mut state, &mut batches, batch);
    assert_flat_restore(&state);
    let mut replay = initial;
    for batch in &batches {
        apply_committed_batch(&mut replay, batch).unwrap();
    }
    assert_eq!(replay, state);
}

fn assert_effect_rollback(state: &mut MagicState, value: &EffectState) {
    let mut changed = value.clone();
    changed.controller = Some(PlayerId(2));
    for kind in [
        MagicEventKind::EffectCreated(Box::new(effect(state, value.game))),
        MagicEventKind::EffectChanged {
            effect: value.id,
            before: Box::new(value.clone()),
            after: Box::new(changed),
        },
        MagicEventKind::EffectRemoved {
            effect: value.id,
            before: Box::new(value.clone()),
        },
    ] {
        let before = state.clone();
        let invalid = with_failure(state, events(state, vec![kind]));
        assert!(apply_committed_batch(state, &invalid).is_err());
        assert_eq!(
            *state, before,
            "effect payload, allocator and indexes roll back together"
        );
        state.validate().unwrap();
    }
    let before = state.clone();
    let mut foreign = value.clone();
    foreign.game = state.root_game;
    let invalid = events(
        state,
        vec![MagicEventKind::EffectChanged {
            effect: value.id,
            before: Box::new(value.clone()),
            after: Box::new(foreign),
        }],
    );
    assert!(apply_committed_batch(state, &invalid).is_err());
    assert_eq!(
        *state, before,
        "effect changes cannot move payloads between runtimes"
    );
}
