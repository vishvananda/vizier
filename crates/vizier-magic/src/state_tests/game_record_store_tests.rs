use super::*;
use vizier_core::Hash256;

fn schema(state: &mut MagicState, retention: RecordRetention) {
    let extension_hash = Hash256([19; 32]);
    state.header.extension_hashes.push(extension_hash);
    state.header.extension_hashes.sort();
    std::sync::Arc::make_mut(&mut state.record_schemas).insert(
        RecordSchemaId(1),
        RecordSchema {
            id: RecordSchemaId(1),
            version: 1,
            extension_hash,
            content_hash: Hash256([20; 32]),
            allowed_owners: vec![RecordOwnerKind::Game, RecordOwnerKind::Object],
            retention,
            fields: vec![
                RecordFieldSchema {
                    tag: 1,
                    kind: RecordFieldKind::Scalar(RecordScalarType::Integer),
                    required: true,
                    default: None,
                    visibility: RecordVisibility::Private,
                    canonical: true,
                    migration: RecordMigration::RejectMissing,
                    read_capability: RuleTag(1),
                    write_capability: RuleTag(2),
                },
                RecordFieldSchema {
                    tag: 2,
                    kind: RecordFieldKind::Record {
                        schema: RecordSchemaId(1),
                    },
                    required: false,
                    default: None,
                    visibility: RecordVisibility::Private,
                    canonical: true,
                    migration: RecordMigration::RejectMissing,
                    read_capability: RuleTag(1),
                    write_capability: RuleTag(2),
                },
            ],
        },
    );
}

fn add_record(state: &mut MagicState, game: GameInstanceId, status: RecordStatus) -> RecordId {
    state
        .records_mut()
        .insert_with(|id| ExtensionRecord {
            id,
            game,
            schema: RecordSchemaId(1),
            owner: RecordOwner::Game(game),
            fields: vec![
                Some(RecordValue::Scalar(TypedValue::Integer(17_i64.into()))),
                None,
            ],
            status,
        })
        .unwrap()
}

fn complete_child(state: &mut MagicState, child: FlowAddress) -> Vec<CommittedEvent> {
    let batch = events(
        state,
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
    apply_committed_batch(state, &batch).unwrap();
    batch
}

fn assert_record_hash_encoding(state: &MagicState) {
    let flat = vizier_core::DenseArena::<RecordKey, _>::from_values(
        state.records().values().cloned().collect(),
    )
    .unwrap();
    let mut before = vizier_core::CanonicalHasher::new(b"record-storage-proof");
    let mut after = vizier_core::CanonicalHasher::new(b"record-storage-proof");
    crate::state::hash::hash_dense_arena(
        &mut before,
        &flat,
        crate::state::hash_entity::hash_record,
    );
    crate::state::hash::hash_records(&mut after, state.records());
    assert_eq!(before.finish(), after.finish());
}

#[test]
fn game_records_retire_to_history_and_rollback_restores_their_allocations() {
    let (mut state, _) = crate::state::event_tests::state_with_damage_sources();
    schema(&mut state, RecordRetention::OwnerLifetime);
    let parent = state.active_flow_address();
    let parent_record = add_record(&mut state, parent.game, RecordStatus::Live);
    let (batch, child) = child_events(&state);
    apply_committed_batch(&mut state, &batch).unwrap();
    let child_record = add_record(&mut state, child.game, RecordStatus::Live);
    let tombstone_status = RecordStatus::Tombstone {
        removed_at: state.next_event,
    };
    let tombstone = add_record(&mut state, child.game, tombstone_status);
    add_record(&mut state, parent.game, RecordStatus::Live);
    let final_child = add_record(&mut state, child.game, RecordStatus::Live);
    let binding = std::sync::Arc::make_mut(&mut state.owner_bindings)
        .insert_with(|id| OwnerBindingState {
            id,
            game: child.game,
            kind: OwnerBindingKindId(1),
            effective_owner: PlayerId(2),
            source: RulesSource::Rule(RuleTag(1)),
            changed_at: EventSeq(1),
            retired_at: None,
        })
        .unwrap();
    assert!(
        state
            .flow_context(parent)
            .unwrap()
            .record(child_record)
            .is_none()
    );
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .record(parent_record)
            .is_none()
    );
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .record(tombstone)
            .is_none()
    );
    assert_eq!(
        state
            .flow_context(child)
            .unwrap()
            .records()
            .map(|record| record.id)
            .collect::<Vec<_>>(),
        [child_record, final_child]
    );
    let mut foreign = state.clone();
    foreign.records_mut().get_mut(child_record).unwrap().fields[1] =
        Some(RecordValue::Record(parent_record));
    assert_eq!(
        foreign.validate(),
        Err(StateValidationError::InvalidRecordValue)
    );
    state.records_mut().get_mut(final_child).unwrap().fields[1] =
        Some(RecordValue::Record(tombstone));
    state.validate().unwrap();
    assert_flat_restore(&state);
    assert_record_hash_encoding(&state);
    let replay_start = state.clone();
    let complete = complete_child(&mut state, child);
    let before = state.clone();
    let original_runtime = std::ptr::from_ref(state.instances.runtime(child.game).unwrap());
    let original_fields = state.records().get(child_record).unwrap().fields.as_ptr();
    let retired = retirement_events(&state);
    let mut invalid = retired.clone();
    let mut failure = retired.last().unwrap().clone();
    failure.sequence = EventSeq(failure.sequence.0 + 1);
    failure.kind = MagicEventKind::LifeChanged {
        game: parent.game,
        player: PlayerId(1),
        before: 999_i64.into(),
        after: 0_i64.into(),
    };
    invalid.push(failure);
    assert!(apply_committed_batch(&mut state, &invalid).is_err());
    assert_eq!(state, before);
    assert_eq!(
        std::ptr::from_ref(state.instances.runtime(child.game).unwrap()),
        original_runtime
    );
    assert_eq!(
        state.records().get(child_record).unwrap().fields.as_ptr(),
        original_fields
    );
    let before_owner_bindings = before.owner_bindings.clone();
    let before_parent_record = before.records().get(parent_record).unwrap().clone();
    drop(before);
    let mut incremental = IncrementalStateHash::from_state(&state);
    apply_committed_batch(&mut state, &retired).unwrap();
    incremental.refresh_after_batch(&state, &retired);
    assert_eq!(incremental.root(), state.canonical_hash());
    assert!(state.instances.runtime(child.game).is_none());
    assert_eq!(state.owner_bindings, before_owner_bindings);
    assert_eq!(
        state.owner_bindings.get(binding).unwrap().effective_owner,
        PlayerId(2)
    );
    assert!(state.records().in_game(child.game).next().is_none());
    assert_eq!(
        state.records().get(child_record).unwrap().fields.as_ptr(),
        original_fields
    );
    assert_eq!(
        state.records().get(parent_record).unwrap(),
        &before_parent_record
    );
    assert_eq!(
        state.records().get(tombstone).unwrap().status,
        tombstone_status
    );
    for id in [child_record, final_child] {
        assert_eq!(
            state.records().get(id).unwrap().status,
            RecordStatus::Tombstone {
                removed_at: retired[0].sequence
            }
        );
        assert!(state.records_mut().get_mut(id).is_none());
    }
    assert_flat_restore(&state);
    assert_record_hash_encoding(&state);
    let mut replay = replay_start;
    crate::state::event::apply_committed_batch_production(&mut replay, &complete).unwrap();
    crate::state::event::apply_committed_batch_production(&mut replay, &retired).unwrap();
    assert_eq!(replay, state);
    let expected_id = RecordId::from_index(state.records().len().try_into().unwrap());
    assert_eq!(
        add_record(&mut state, parent.game, RecordStatus::Live),
        expected_id
    );
    assert_flat_restore(&state);
    let mut corrupt = state.clone();
    let GameInstanceRecord::Retired(history) = corrupt.instances.record_mut(child.game).unwrap()
    else {
        panic!("history")
    };
    history.record_payloads.entries[0].status = RecordStatus::Live;
    assert_eq!(
        corrupt.validate(),
        Err(StateValidationError::InvalidRecordOwner)
    );
}

#[test]
fn zone_following_records_stay_within_their_declared_game() {
    let (mut state, objects) = crate::state::event_tests::state_with_damage_sources();
    schema(&mut state, RecordRetention::FollowObjectZoneChange);
    let parent = state.active_flow_address();
    let record = add_record(&mut state, parent.game, RecordStatus::Live);
    state.records_mut().get_mut(record).unwrap().owner = RecordOwner::Object(objects[1]);
    let same_game = move_card(&state, objects[1], parent);
    let successor = same_game.transitions[0].successors[0].object.id;
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(same_game)]);
    apply_committed_batch(&mut state, &batch).unwrap();
    assert_eq!(
        state.records().get(record).unwrap().owner,
        RecordOwner::Object(successor)
    );
    assert!(state.flow_context(parent).unwrap().record(record).is_some());
    let (batch, child) = child_events(&state);
    apply_committed_batch(&mut state, &batch).unwrap();
    let crossed = move_card(&state, successor, child);
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(crossed)]);
    let before = state.clone();
    apply_committed_batch(&mut state, &batch).unwrap();
    let value = state.records().get(record).unwrap();
    assert_eq!(value.game, parent.game);
    assert_eq!(value.owner, RecordOwner::Object(successor));
    assert!(matches!(value.status, RecordStatus::Tombstone { .. }));
    assert!(state.flow_context(parent).unwrap().record(record).is_none());
    assert!(state.flow_context(child).unwrap().record(record).is_none());
    let mut replay = before;
    apply_committed_batch(&mut replay, &batch).unwrap();
    assert_eq!(state, replay);
    assert_flat_restore(&state);
}

#[test]
fn zone_record_migration_rebinds_scalar_and_list_fields_in_live_and_retired_records() {
    let (mut state, objects) = crate::state::event_tests::state_with_damage_sources();
    schema(&mut state, RecordRetention::FollowObjectZoneChange);
    let address = state.active_flow_address();
    let fields = &mut std::sync::Arc::make_mut(&mut state.record_schemas)
        .get_mut(&RecordSchemaId(1))
        .unwrap()
        .fields;
    let mut scalar = fields[0].clone();
    scalar.tag = 3;
    scalar.kind = RecordFieldKind::Scalar(RecordScalarType::Object);
    let mut list = scalar.clone();
    list.tag = 4;
    list.kind = RecordFieldKind::List {
        element: RecordScalarType::Object,
        min_items: 0,
        max_items: 3,
        unique: false,
    };
    fields.extend([scalar, list]);
    let mut ids = vec![];
    for (owner, status) in [
        (RecordOwner::Game(address.game), RecordStatus::Live),
        (RecordOwner::Object(objects[1]), RecordStatus::Live),
        (
            RecordOwner::Object(objects[1]),
            RecordStatus::Tombstone {
                removed_at: state.next_event,
            },
        ),
    ] {
        let id = add_record(&mut state, address.game, status);
        let record = state.records_mut().get_mut(id).unwrap();
        record.owner = owner;
        let target = TypedValue::Object(ObjectReference::Live(objects[1]));
        record.fields.extend([
            Some(RecordValue::Scalar(target.clone())),
            Some(RecordValue::List(vec![target.clone(), target])),
        ]);
        ids.push(id);
    }
    state.validate().unwrap();
    let original = state.clone();
    let movement = move_card(&state, objects[1], address);
    let snapshot = movement.transitions[0].last_known.id;
    let successor = movement.transitions[0].successors[0].object.id;
    let events = events(&state, vec![MagicEventKind::ZoneChanged(movement)]);
    apply_committed_batch(&mut state, &events).unwrap();
    for &id in &ids {
        let record = state.records().get(id).unwrap();
        let target = TypedValue::Object(ObjectReference::LastKnown(snapshot));
        assert_eq!(
            &record.fields[2..],
            &[
                Some(RecordValue::Scalar(target.clone())),
                Some(RecordValue::List(vec![target.clone(), target]))
            ]
        );
    }
    assert_eq!(
        state.records().get(ids[1]).unwrap().owner,
        RecordOwner::Object(successor)
    );
    assert_eq!(
        state.records().get(ids[2]).unwrap().status,
        original.records().get(ids[2]).unwrap().status
    );
    let mut replay = original;
    apply_committed_batch(&mut replay, &events).unwrap();
    assert_eq!(state, replay);
    assert_flat_restore(&state);
    assert_record_hash_encoding(&state);
}
