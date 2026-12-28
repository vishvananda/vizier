use super::*;
use crate::state::{EventTransaction, VisibilityScope};

#[test]
fn last_known_index_restores_prior_snapshots_and_distinguishes_generations() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut initial = new_state();
    let hand = region(&initial, ZoneKind::Hand, Some(PlayerId(1)));
    let object = add_card(&mut initial, &pack, PlayerId(1), hand);
    let batch = propose_zone_changes(
        &initial,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::retire(object)],
    )
    .unwrap();
    let template = &batch.transitions[0].last_known;
    let next = ObjectId::from_parts(object.slot, object.generation + 1);
    let mut store = crate::state::LastKnownStore::default();
    let mut checkpoints = vec![store.clone()];
    for (index, incarnation) in [object, object, next, object].into_iter().enumerate() {
        let id = crate::state::LastKnownId::from_index(u32::try_from(index).unwrap());
        let mut snapshot = template.clone();
        snapshot.id = id;
        snapshot.object.id = incarnation;
        assert_eq!(store.insert(snapshot), Ok(id));
        assert_eq!(store.latest_for(incarnation), Some(id));
        assert_eq!(crate::state::LastKnownStore::from(store.record()), store);
        checkpoints.push(store.clone());
    }
    assert_ne!(store.latest_for(object), store.latest_for(next));
    let unchanged = store.clone();
    assert!(
        store
            .rollback_append(crate::state::LastKnownId::from_index(0))
            .is_err()
    );
    assert_eq!(store, unchanged);
    for index in (0..4).rev() {
        store
            .rollback_append(crate::state::LastKnownId::from_index(index))
            .unwrap();
        assert_eq!(store, checkpoints[usize::try_from(index).unwrap()]);
        assert_eq!(crate::state::LastKnownStore::from(store.record()), store);
    }
    assert_eq!(store.latest_for(object), None);
    assert_eq!(store.latest_for(next), None);
}

pub(super) fn assert_retained_resolution(initial: &MagicState, pack: &CardPack, ability: ObjectId) {
    let address = initial.active_flow_address();
    let batch = propose_zone_changes(
        initial,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::retire(ability)],
    )
    .unwrap();
    let reference = ObjectReference::LastKnown(batch.transitions[0].last_known.id);
    let event = zone_event(initial, batch);
    for production in [false, true] {
        let mut state = initial.clone();
        for rollback in [true, false] {
            let mut transaction = if production {
                EventTransaction::new_production(&mut state, 32)
            } else {
                EventTransaction::new(&mut state, 32)
            };
            transaction.stage(&event).unwrap();
            let staged = transaction.state();
            assert!(staged.objects().get(ability).is_none());
            assert_eq!(
                staged
                    .instances
                    .get(address.game)
                    .unwrap()
                    .flows
                    .get(address.flow)
                    .unwrap()
                    .stack
                    .resolving,
                Some(reference.clone())
            );
            staged.validate().unwrap();
            if rollback {
                assert_eq!(
                    transaction.commit_with(|_| Err::<(), _>(EventApplyError::Precondition)),
                    Err(EventApplyError::Precondition)
                );
                assert_eq!(&state, initial);
                assert_eq!(state.canonical_hash(), initial.canonical_hash());
            } else {
                transaction.commit().unwrap();
            }
        }
        let mut replay = initial.clone();
        apply_committed_event(&mut replay, &event).unwrap();
        assert_eq!(state, replay);
        let mut invalid = state.clone();
        invalid
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .stack
            .resolving = Some(ObjectReference::Live(ability));
        assert!(invalid.validate().is_err());
        invalid
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .stack
            .resolving = Some(ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(0),
        ));
        assert!(
            invalid.validate().is_err(),
            "a permanent's snapshot is not a resolving ability"
        );
        let mut stop = CommittedEvent {
            sequence: state.next_event,
            kind: MagicEventKind::StackResolvingChanged {
                game: address.game,
                flow: address.flow,
                before: Some(ability),
                after: None,
                observed_start: None,
                observed_draw_floor: None,
                illegal_slots: Vec::new(),
            },
            ..event.clone()
        };
        stop.provenance.transaction = state.next_transaction;
        let before_stop = state.clone();
        {
            let mut transaction = EventTransaction::new_production(&mut state, 4);
            transaction.stage(&stop).unwrap();
            // Dropping this inverse must restore the actual LastKnown reference,
            // not synthesize a Live reference from the event's incarnation ID.
        }
        assert_eq!(state, before_stop);
        assert_eq!(state.canonical_hash(), before_stop.canonical_hash());
        apply_committed_event(&mut state, &stop).unwrap();
        assert!(
            state
                .instances
                .get(address.game)
                .unwrap()
                .flows
                .get(address.flow)
                .unwrap()
                .stack
                .resolving
                .is_none()
        );
        state.validate().unwrap();
    }
}

#[test]
fn removed_cards_follow_current_ownership_and_rollback_atomically() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut initial = new_state();
    let hand = region(&initial, ZoneKind::Hand, Some(PlayerId(1)));
    let object = add_card(&mut initial, &pack, PlayerId(1), hand);
    let component = initial
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let owner = CommittedEvent {
        sequence: initial.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(800)),
            cause: CauseRef::Rule(RuleTag(800)),
            parent: None,
            transaction: initial.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::ComponentOwnerChanged {
            component,
            before: ComponentOwner::Player(PlayerId(1)),
            after: ComponentOwner::Player(PlayerId(2)),
        },
    };
    apply_committed_event(&mut initial, &owner).unwrap();
    let batch = propose_zone_changes(
        &initial,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::retire(object)],
    )
    .unwrap();
    let event = zone_event(&initial, batch);
    let mut outcomes = Vec::new();
    for production in [false, true] {
        let mut state = initial.clone();
        for fail_after_retirement in [true, false] {
            let mut transaction = if production {
                EventTransaction::new_production(&mut state, 32)
            } else {
                EventTransaction::new(&mut state, 32)
            };
            transaction.stage(&event).unwrap();
            assert_eq!(
                transaction
                    .state()
                    .outside_component_pool(initial.root_game, component),
                Some((initial.root_game, PlayerId(2)))
            );
            assert!(
                transaction
                    .state()
                    .outside_game_components(initial.root_game, PlayerId(1))
                    .unwrap()
                    .is_empty()
            );
            if fail_after_retirement {
                let invalid = CommittedEvent {
                    sequence: transaction.state().next_event,
                    provenance: event.provenance.clone(),
                    visibility: VisibilityScope::Public,
                    kind: MagicEventKind::LifeChanged {
                        game: initial.root_game,
                        player: PlayerId(2),
                        before: 99_i64.into(),
                        after: 1_i64.into(),
                    },
                };
                assert_eq!(
                    transaction.stage(&invalid),
                    Err(EventApplyError::Precondition)
                );
                drop(transaction);
                assert_eq!(state, initial);
                assert_eq!(state.canonical_hash(), initial.canonical_hash());
            } else {
                transaction.commit().unwrap();
            }
        }
        state.validate().unwrap();
        let mut replay = initial.clone();
        apply_committed_event(&mut replay, &event).unwrap();
        assert_eq!(replay, state);
        assert_eq!(replay.canonical_hash(), state.canonical_hash());
        outcomes.push(state);
    }
    assert_eq!(outcomes[0], outcomes[1]);
}

/// A snapshot keeps an object as it was, and a designation the object held
/// from itself -- a number a permanent chose for itself -- named the live
/// object after the object was gone. Every other reference to it had been
/// moved to the snapshot; that one, inside the snapshot, had not, and the
/// state refused to commit the zone change that made it.
#[test]
fn a_departed_objects_own_designation_names_its_snapshot() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut initial = new_state();
    let hand = region(&initial, ZoneKind::Hand, Some(PlayerId(1)));
    let object = add_card(&mut initial, &pack, PlayerId(1), hand);
    let created_at = initial.next_timestamp;
    initial
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .designations
        .push(crate::state::DesignationState {
            id: crate::state::DesignationOccurrenceId(1),
            kind: crate::state::CHOSEN_INTEGER_DESIGNATION,
            slot: 0,
            value: TypedValue::Integer(6.into()),
            source: RulesSource::Object(ObjectReference::Live(object)),
            created_at,
            duration: Duration::Permanent,
        });
    initial.validate().unwrap();
    let graveyard = region(&initial, ZoneKind::Graveyard, Some(PlayerId(1)));
    let batch = propose_zone_changes(
        &initial,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            object,
            initial.root_game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .unwrap();
    let event = zone_event(&initial, batch);
    let mut state = initial.clone();
    let mut transaction = EventTransaction::new(&mut state, 32);
    transaction.stage(&event).unwrap();
    transaction.commit().unwrap();
    state.validate().unwrap();
}
