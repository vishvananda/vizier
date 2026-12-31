use super::*;
use crate::state::{ContinuationId, EndReason, GameInstanceId, PlayerOutcome, WinLossDraw};
use vizier_core::DenseArena;

fn state_with_retired_game_record() -> EditableState {
    use crate::state::{
        GameInstanceHistory, GameInstanceRecord, GameInstances, GameRecordStore, HistoricalFlow,
        HistoricalRegion, SuspendedParent,
    };
    let mut state = state_with_extension_records();
    let root = state.instances.get(state.root_game).unwrap().clone();
    let child = GameInstanceId::from_index(1);
    let history = GameInstanceHistory {
        id: child,
        parent: SuspendedParent {
            game: state.root_game,
            flow: state.scheduler.active.flow,
            continuation: ContinuationId(1),
        },
        completed_at: EventSeq(5),
        retired_at: EventSeq(6),
        outcomes: root
            .players
            .keys()
            .map(|player| PlayerOutcome {
                player: *player,
                result: WinLossDraw::Draw,
            })
            .collect(),
        reason: EndReason::Rule(RuleTag(729)),
        players: root.players.keys().copied().collect(),
        teams: root.teams.keys().copied().collect(),
        regions: DenseArena::from_values(
            root.regions
                .values()
                .iter()
                .map(|region| HistoricalRegion {
                    kind: region.kind,
                    scope: region.scope,
                    containers: region.containers.iter().map(|(id, _)| id).collect(),
                })
                .collect(),
        )
        .unwrap(),
        flows: root
            .flows
            .iter()
            .map(|(id, flow)| HistoricalFlow {
                id,
                last_turn: flow.turn.turn,
            })
            .collect(),
        record_payloads: GameRecordStore::default(),
    };
    let mut records = state.records().values().cloned().collect::<Vec<_>>();
    let mut historical = records[2].clone();
    historical.id = crate::state::RecordId::from_index(3);
    historical.game = child;
    historical.owner = RecordOwner::Game(child);
    historical.status = RecordStatus::Tombstone {
        removed_at: EventSeq(6),
    };
    records.push(historical);
    let mut instances = GameInstances::from_records(vec![
        GameInstanceRecord::live(root),
        GameInstanceRecord::Retired(Box::new(history)),
    ])
    .unwrap();
    state.object_directory = instances.load_objects(state.objects().snapshot()).unwrap();
    state.effect_directory = instances.load_effects(state.effects().snapshot()).unwrap();
    state.relation_directory = instances
        .load_relations(state.relations().snapshot())
        .unwrap();
    state.record_directory = instances.load_records(records).unwrap();
    state.instances = instances;
    state
}

#[test]
fn retired_game_record_history_uses_flat_wire_and_rejects_live_records() {
    let state = state_with_retired_game_record();
    let restored = round_trip(&state);
    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
    let id = crate::state::RecordId::from_index(3);
    assert!(matches!(
        restored.records().get(id).unwrap().status,
        RecordStatus::Tombstone { .. }
    ));
    assert!(
        restored
            .domain()
            .records()
            .in_game(GameInstanceId::from_index(1))
            .next()
            .is_none()
    );
    let mut invalid = super::super::state::encode_state(&state.domain());
    assert_eq!(invalid.records.len(), 4);
    invalid.records[3].status = invalid.records[0].status;
    let error = super::super::state::decode_state(invalid).unwrap_err();
    assert_eq!(error.kind, super::super::WireErrorKind::InvalidArena);
}

#[test]
fn frozen_extension_schemas_and_tombstones_round_trip() {
    let state = state_with_extension_records();

    let restored = round_trip(&state);

    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
    let mut changed = state.clone();
    changed
        .record_schemas
        .get_mut(&RecordSchemaId(1))
        .expect("schema")
        .fields[0]
        .read_capability = RuleTag(99);
    assert_ne!(changed.canonical_hash(), state.canonical_hash());
}

#[test]
fn extension_records_reject_unknown_schema_wrong_type_and_bounds() {
    let mut unknown = state_with_extension_records();
    unknown
        .records_mut()
        .get_mut(crate::state::RecordId::from_index(0))
        .expect("record")
        .schema = RecordSchemaId(99);
    assert_wire_invalid(&unknown);

    let mut wrong_type = state_with_extension_records();
    wrong_type
        .records_mut()
        .get_mut(crate::state::RecordId::from_index(0))
        .expect("record")
        .fields[0] = Some(RecordValue::Scalar(TypedValue::Integer(1_i64.into())));
    assert_wire_invalid(&wrong_type);

    let mut oversized = state_with_extension_records();
    oversized
        .records_mut()
        .get_mut(crate::state::RecordId::from_index(0))
        .expect("record")
        .fields[1] = Some(RecordValue::List(vec![
        TypedValue::Rule(RuleTag(1)),
        TypedValue::Rule(RuleTag(2)),
        TypedValue::Rule(RuleTag(3)),
        TypedValue::Rule(RuleTag(4)),
    ]));
    assert_wire_invalid(&oversized);

    let mut bad_semantic = state_with_extension_records();
    bad_semantic
        .records_mut()
        .get_mut(crate::state::RecordId::from_index(0))
        .expect("record")
        .fields[1] = Some(RecordValue::List(vec![TypedValue::Rule(RuleTag(100))]));
    assert_wire_invalid(&bad_semantic);
}

#[test]
fn card_like_face_and_copy_state_round_trip() {
    let mut state = new_state();
    let game = state.root_game;
    let hand = state.instances.get(game).expect("root").players[&PlayerId(1)]
        .regions
        .hand;
    let object = add_virtual(
        &mut state,
        PlayerId(1),
        ObjectLocation {
            region: hand,
            container: None,
        },
    );
    let Representation::CardLike(card) = &mut state
        .objects_mut()
        .get_mut(object)
        .expect("object")
        .representation
    else {
        panic!("virtual object should be card-like");
    };
    card.face.orientation = FaceOrientation::Transformed;
    card.face.cast_method = Some(RuleTag(41));
    card.copy = Some(Box::new(CopyState {
        copiable: CopiableValues {
            mana_cost: Some(vizier_content_magic::CostExprId::from_index(17)),
            name: CardNameId::from_index(7),
            colors: ColorSet::from_bits(0b1_0010).expect("colors"),
            type_line: TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: vizier_content_magic::TypeList::default(),
                subtypes: vizier_content_magic::TypeList::default(),
            },
            abilities: [AbilityDefId::from_index(3)].into(),
            keywords: [vizier_content_magic::KeywordAbilityId::from_index(5)].into(),
            power: Some(2_i64.into()),
            toughness: Some(3_i64.into()),
            loyalty: None,
            defense: Some(1_i64.into()),
        },
        copied_from: ObjectReference::Live(object),
        creator: None,
        established_at: Timestamp(1),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));

    let restored = round_trip(&state);

    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
    let committed = state.canonical_hash();
    for cost in [Some(vizier_content_magic::CostExprId::from_index(0)), None] {
        let Representation::CardLike(card) =
            &mut state.objects_mut().get_mut(object).unwrap().representation
        else {
            panic!("card");
        };
        card.copy.as_mut().unwrap().copiable.mana_cost = cost;
        assert_ne!(
            state.canonical_hash(),
            committed,
            "the copied cost is committed"
        );
        assert_eq!(
            round_trip(&state),
            state,
            "zero and absent costs remain distinct"
        );
    }
}

#[test]
fn effect_references_are_validated_before_restore() {
    let mut state = new_state();
    let game = state.root_game;
    let missing = ObjectId::try_from_parts(700, 1).expect("missing object ID");
    state
        .effects_mut()
        .insert_with(|id| EffectState {
            id,
            game,
            flow: None,
            source: RulesSource::Rule(RuleTag(90)),
            controller: Some(PlayerId(1)),
            created_at: Timestamp(1),
            duration: Duration::Permanent,
            program: ProgramId::from_index(0),
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(missing)]),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                    operation: EffectKindId(1),
                    capture_range: 0..0,
                    timestamp: Timestamp(1),
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: Vec::new(),
        })
        .expect("effect");

    assert_wire_invalid(&state);
}

#[test]
fn container_order_survives_wire_snapshot_restore() {
    let mut state = new_state();
    let game = state.root_game;
    let hand = state.instances.get(game).expect("root").players[&PlayerId(1)]
        .regions
        .hand;
    let container = state
        .instances
        .get_mut(game)
        .expect("root")
        .regions
        .get_mut(hand)
        .expect("hand")
        .containers
        .insert_with(|id| RegionContainerState {
            id,
            kind: RegionContainerKind::FaceDownGroup,
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::OwnerOnly,
            objects: Vec::new(),
            identity_epoch: 0,
        })
        .expect("container");
    let location = ObjectLocation {
        region: hand,
        container: Some(container),
    };
    let first = add_virtual(&mut state, PlayerId(1), location);
    let second = add_virtual(&mut state, PlayerId(1), location);

    let restored = round_trip(&state);
    let objects = &restored
        .instances
        .get(game)
        .expect("root")
        .regions
        .get(hand)
        .expect("hand")
        .containers
        .get(container)
        .expect("container")
        .objects;
    assert_eq!(objects, &[first, second]);
}

#[test]
fn duplicate_region_membership_is_rejected_by_wire_restore() {
    let mut state = new_state();
    let game = state.root_game;
    let player = &state.instances.get(game).expect("root").players[&PlayerId(1)];
    let hand = player.regions.hand;
    let graveyard = player.regions.graveyard;
    let object = add_virtual(
        &mut state,
        PlayerId(1),
        ObjectLocation {
            region: hand,
            container: None,
        },
    );
    state
        .instances
        .get_mut(game)
        .expect("root")
        .regions
        .get_mut(graveyard)
        .expect("graveyard")
        .loose_objects
        .push(object);

    assert_wire_invalid(&state);
}

#[test]
fn component_conservation_is_checked_by_wire_restore() {
    let mut state = new_state();
    let game = state.root_game;
    let hand = state.instances.get(game).expect("root").players[&PlayerId(1)]
        .regions
        .hand;
    let object = add_virtual(
        &mut state,
        PlayerId(1),
        ObjectLocation {
            region: hand,
            container: None,
        },
    );
    state
        .components
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(PlayerId(1)),
            definition: CardDefId::from_index(0),
            origin: ComponentOrigin::Deck {
                seat: crate::state::SeatId(0),
                slot: 0,
            },
            current_object: Some(object),
            designations: Vec::new(),
        })
        .expect("component");

    assert_wire_invalid(&state);
}

#[test]
fn relation_endpoints_are_checked_by_wire_restore() {
    let mut state = new_state();
    let game = state.root_game;
    state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game,
            kind: RelationKind::Goad,
            from: RelationEndpoint::Player(PlayerId(1)),
            to: RelationEndpoint::Player(PlayerId(99)),
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(0),
            duration: crate::state::Duration::Permanent,
        })
        .expect("relation");

    assert_wire_invalid(&state);
}

#[test]
fn stack_region_scope_is_checked_by_wire_restore() {
    let mut state = new_state();
    let address = *state.scheduler.runnable.front().expect("root flow");
    let stack = state
        .instances
        .get(address.game)
        .and_then(|game| game.flows.get(address.flow))
        .expect("flow")
        .stack
        .region;
    state
        .instances
        .get_mut(address.game)
        .expect("game")
        .regions
        .get_mut(stack)
        .expect("stack")
        .scope = crate::state::RegionScope::Shared;

    assert_wire_invalid(&state);
}
