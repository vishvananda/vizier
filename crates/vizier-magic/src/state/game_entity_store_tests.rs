use vizier_core::{ArenaError, ArenaSlotSnapshot, GenerationalArena, GenerationalArenaSnapshot};

use super::*;
use crate::state::game_entity_store::{GameEntityLocation, GameEntityStore};

type Payload = (GameInstanceId, u32);
type Store = GameEntityStore<RelationKey, Payload>;

#[path = "game_effect_store_tests.rs"]
mod effects;

#[path = "game_object_store_tests.rs"]
mod objects;

#[path = "game_index_isolation_tests.rs"]
mod indexes;

#[path = "game_record_store_tests.rs"]
mod records;

fn assert_allocation_parity(
    legacy: &GenerationalArena<RelationKey, Payload>,
    directory: &GameEntityDirectory<RelationKey>,
    stores: &[Store; 2],
) {
    assert_eq!(legacy.free_stack(), directory.free_stack());
    assert_eq!(legacy.next_ids(4), directory.next_ids(4));
    assert_eq!(legacy.slots().len(), directory.slots().len());
    let actual = directory
        .iter()
        .map(|(id, location)| {
            let value = stores[usize::try_from(location.game.index()).unwrap()]
                .get(directory, id)
                .unwrap();
            (id, *value)
        })
        .collect::<Vec<_>>();
    let expected = legacy
        .iter()
        .map(|(id, value)| (id, *value))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    for (index, store) in stores.iter().enumerate() {
        let game = GameInstanceId::from_index(u32::try_from(index).unwrap());
        assert_eq!(
            store
                .iter()
                .map(|(id, value)| (id, *value))
                .collect::<Vec<_>>(),
            expected
                .iter()
                .copied()
                .filter(|(_, value)| value.0 == game)
                .collect::<Vec<_>>()
        );
    }
    assert_storage_restore(legacy, directory, stores);
}

fn assert_storage_restore(
    legacy: &GenerationalArena<RelationKey, Payload>,
    directory: &GameEntityDirectory<RelationKey>,
    stores: &[Store; 2],
) {
    let mut restored = [0, 1].map(|game| Store::new(GameInstanceId::from_index(game)));
    let slots = legacy
        .snapshot()
        .slots
        .into_iter()
        .enumerate()
        .map(|(slot, value)| match value {
            ArenaSlotSnapshot::Vacant { generation } => ArenaSlotSnapshot::Vacant { generation },
            ArenaSlotSnapshot::Occupied { generation, value } => {
                let id = RelationId::from_parts(u32::try_from(slot).unwrap(), generation);
                let position = restored[usize::try_from(value.0.index()).unwrap()]
                    .load(id, value)
                    .unwrap();
                ArenaSlotSnapshot::Occupied {
                    generation,
                    value: GameEntityLocation {
                        game: value.0,
                        position,
                    },
                }
            }
        })
        .collect();
    let restored_directory = GameEntityDirectory::from_snapshot(GenerationalArenaSnapshot {
        slots,
        free: legacy.free_stack().to_vec(),
    })
    .unwrap();
    assert_eq!(&restored_directory, directory);
    assert_eq!(
        &restored, stores,
        "packed positions are derived, not logical state"
    );
    for (id, value) in legacy.iter() {
        assert_eq!(
            restored[usize::try_from(value.0.index()).unwrap()].get(&restored_directory, id),
            Some(value)
        );
    }
}

#[test]
fn owned_payloads_preserve_allocator_order_and_rollback() {
    let mut legacy = GenerationalArena::<RelationKey, Payload>::new();
    let mut directory = GameEntityDirectory::new();
    let mut stores = [0, 1].map(|game| Store::new(GameInstanceId::from_index(game)));
    let mut live = Vec::new();
    for step in 0..64 {
        let owner = usize::try_from(step % 2).unwrap();
        let game = GameInstanceId::from_index(step % 2);
        let value = (game, step);
        let id = legacy.insert(value).unwrap();
        assert_eq!(
            stores[owner]
                .insert_with(&mut directory, |_| value)
                .unwrap(),
            id
        );
        if step % 4 == 0 {
            assert_eq!(
                stores[owner].rollback_insert(&mut directory, id).unwrap(),
                legacy.rollback_insert(id).unwrap()
            );
        } else {
            live.push(id);
        }
        if step % 3 == 2 {
            let id = live.remove(0);
            let value = legacy.remove(id).unwrap();
            let owner = usize::try_from(value.0.index()).unwrap();
            assert_eq!(stores[owner].remove(&mut directory, id).unwrap(), value);
            assert!(directory.get(id).is_none());
            assert!(stores[owner].get(&directory, id).is_none());
            if step % 2 == 0 {
                stores[owner]
                    .rollback_remove(&mut directory, id, value)
                    .unwrap();
                legacy.rollback_remove(id, value).unwrap();
                live.push(id);
            }
        }
        assert_allocation_parity(&legacy, &directory, &stores);
    }
    let child_ids = stores[1].iter().map(|(id, _)| id).collect::<Vec<_>>();
    for id in child_ids {
        assert_eq!(
            stores[1].remove(&mut directory, id).unwrap(),
            legacy.remove(id).unwrap()
        );
    }
    assert!(stores[1].is_empty());
    assert_allocation_parity(&legacy, &directory, &stores);
    let replacement = (GameInstanceId::from_index(0), 65);
    assert_eq!(
        stores[0]
            .insert_with(&mut directory, |_| replacement)
            .unwrap(),
        legacy.insert(replacement).unwrap()
    );
    assert_allocation_parity(&legacy, &directory, &stores);
}

#[test]
fn foreign_and_exhausted_removals_preserve_owned_payloads() {
    let parent = GameInstanceId::from_index(0);
    let child = GameInstanceId::from_index(1);
    let id = RelationId::from_parts(0, u32::MAX);
    let mut directory = GameEntityDirectory::from_snapshot(GenerationalArenaSnapshot {
        slots: vec![ArenaSlotSnapshot::Occupied {
            generation: u32::MAX,
            value: GameEntityLocation {
                game: parent,
                position: 0,
            },
        }],
        free: vec![],
    })
    .unwrap();
    let mut parent_store = Store::new(parent);
    let mut child_store = Store::new(child);
    parent_store.load(id, (parent, 7)).unwrap();
    let before = directory.clone();
    assert_eq!(
        child_store.remove(&mut directory, id),
        Err(ArenaError::StaleId)
    );
    assert_eq!(
        parent_store.remove(&mut directory, id),
        Err(ArenaError::GenerationExhausted { slot: 0 })
    );
    assert_eq!(directory, before);
    assert_eq!(parent_store.get(&directory, id), Some(&(parent, 7)));
    assert!(child_store.is_empty());
}

fn relation(
    state: &MagicState,
    game: GameInstanceId,
    object: vizier_core::ObjectId,
) -> RelationState {
    RelationState {
        id: state.relations().next_ids(1).unwrap()[0],
        game,
        kind: RelationKind::Protector,
        from: RelationEndpoint::Object(object),
        to: RelationEndpoint::Player(PlayerId(1)),
        source: RulesSource::Rule(RuleTag(729)),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    }
}

fn apply_recorded(
    state: &mut MagicState,
    batches: &mut Vec<Vec<CommittedEvent>>,
    batch: Vec<CommittedEvent>,
) {
    let mut incremental = IncrementalStateHash::from_state(state);
    apply_committed_batch(state, &batch).unwrap();
    incremental.refresh_after_batch(state, &batch);
    assert_eq!(incremental.root(), state.canonical_hash());
    batches.push(batch);
}

fn move_card(
    state: &MagicState,
    object: vizier_core::ObjectId,
    address: FlowAddress,
) -> ZoneChangeBatch {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/vertical-slice.jsonl"
    ))
    .unwrap();
    let rules = CharacteristicRules::default();
    propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &rules,
        },
        &[ZoneChangeRequest::move_to(
            object,
            address.game,
            state
                .flow_context(address)
                .unwrap()
                .location(ZoneKind::Library, Some(PlayerId(2)))
                .unwrap(),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .unwrap()
}

fn assert_flat_restore(state: &MagicState) {
    let records = state
        .instances
        .records()
        .values()
        .iter()
        .map(|record| match record {
            GameInstanceRecord::Live(runtime) => GameInstanceRecord::live(runtime.state().clone()),
            GameInstanceRecord::Retired(history) => {
                let mut history = history.clone();
                history.record_payloads = GameRecordStore::default();
                GameInstanceRecord::Retired(history)
            }
        })
        .collect();
    let mut instances = GameInstances::from_records(records).unwrap();
    let object_directory = instances.load_objects(state.objects().snapshot()).unwrap();
    let relation_directory = instances
        .load_relations(state.relations().snapshot())
        .unwrap();
    let effect_directory = instances.load_effects(state.effects().snapshot()).unwrap();
    let record_directory = instances
        .load_records(state.records().values().cloned().collect())
        .unwrap();
    let mut record = state.serialization_record();
    record.instances = instances;
    record.object_directory = object_directory;
    record.relation_directory = relation_directory;
    record.effect_directory = effect_directory;
    record.record_directory = record_directory;
    let restored = MagicState::from_serialization_record(record);
    restored.validate().unwrap();
    assert_eq!(&restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
}

#[test]
fn relations_remain_game_owned_through_transfer_retirement_and_replay() {
    let (mut state, objects) = crate::state::event_tests::state_with_damage_sources();
    let initial = state.clone();
    let parent = state.active_flow_address();
    let mut batches = Vec::new();
    let root_relation = relation(&state, parent.game, objects[0]);
    let root_id = root_relation.id;
    let batch = events(&state, vec![MagicEventKind::RelationCreated(root_relation)]);
    apply_recorded(&mut state, &mut batches, batch);
    let (batch, child) = child_events(&state);
    apply_recorded(&mut state, &mut batches, batch);
    let transfer = move_card(&state, objects[1], child);
    let child_object = transfer.transitions[0].successors[0].object.id;
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(transfer)]);
    apply_recorded(&mut state, &mut batches, batch);
    let child_relation = relation(&state, child.game, child_object);
    let child_id = child_relation.id;
    let batch = events(
        &state,
        vec![MagicEventKind::RelationCreated(child_relation)],
    );
    let before = state.clone();
    let mut invalid = batch.clone();
    invalid.extend(events(
        &state,
        vec![MagicEventKind::LifeChanged {
            game: child.game,
            player: PlayerId(1),
            before: 999_i64.into(),
            after: 0_i64.into(),
        }],
    ));
    invalid[1].sequence.0 += 1;
    assert!(apply_committed_batch(&mut state, &invalid).is_err());
    assert_eq!(
        state, before,
        "relation insertion rollback preserves allocator and game stores"
    );
    apply_recorded(&mut state, &mut batches, batch);
    assert_eq!(
        state
            .flow_context(parent)
            .unwrap()
            .relations()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![root_id]
    );
    assert_eq!(
        state
            .flow_context(child)
            .unwrap()
            .relations()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![child_id]
    );
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .relation(root_id)
            .is_none()
    );
    assert!(
        state
            .flow_context(parent)
            .unwrap()
            .relation(child_id)
            .is_none()
    );
    assert_flat_restore(&state);
    let mut invalid_location = state.clone();
    invalid_location
        .relation_directory
        .get_mut(root_id)
        .unwrap()
        .position = usize::MAX;
    assert!(
        invalid_location
            .flow_context(parent)
            .unwrap()
            .relation(root_id)
            .is_none()
    );
    assert_eq!(
        invalid_location.validate(),
        Err(StateValidationError::InvalidRelation)
    );
    let flat =
        GenerationalArena::<RelationKey, _>::from_snapshot(state.relations().snapshot()).unwrap();
    let mut old = vizier_core::CanonicalHasher::new(b"relation-storage-proof");
    let mut new = vizier_core::CanonicalHasher::new(b"relation-storage-proof");
    crate::state::hash::hash_generational_arena(
        &mut old,
        &flat,
        crate::state::hash_entity::hash_relation,
    );
    crate::state::hash::hash_generational_slots(
        &mut new,
        state.relations().slots(),
        state.relation_directory.free_stack(),
        crate::state::hash_entity::hash_relation,
    );
    assert_eq!(old.finish(), new.finish());
    let returned = move_card(&state, child_object, parent);
    let returned_object = returned.transitions[0].successors[0].object.id;
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(returned)]);
    apply_recorded(&mut state, &mut batches, batch);
    assert!(state.relations().get(child_id).is_none());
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
    let retired = retirement_events(&state);
    apply_recorded(&mut state, &mut batches, retired);
    assert!(state.instances.runtime(child.game).is_none());
    assert!(state.flow_context(child).is_err());
    assert_eq!(
        state
            .relations()
            .iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![root_id]
    );
    let next = relation(&state, parent.game, returned_object);
    assert_eq!(next.id.slot, child_id.slot);
    assert_eq!(next.id.generation, child_id.generation + 1);
    let batch = events(&state, vec![MagicEventKind::RelationCreated(next)]);
    apply_recorded(&mut state, &mut batches, batch);
    assert!(state.relations().get(child_id).is_none());
    assert_flat_restore(&state);
    let mut replay = initial;
    for batch in &batches {
        apply_committed_batch(&mut replay, batch).unwrap();
    }
    assert_eq!(replay, state);
}
