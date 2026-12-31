//! Event-time evidence must not read a created object's later incarnation.

use super::*;
use crate::recipient::knowledge_batch::{KnowledgeBatch, KnowledgeRecord};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, EventTransaction, FaceOrientation, FaceState,
    MagicEventKind, ObjectLineageId, ObjectProvenance, ObjectRole, ObjectState, RegionPlacement,
    Representation, RuleTag, RulesSource, VirtualObjectKind, ZoneChangeRequest,
};

fn create(engine: &MagicEngine, zone: ZoneKind, placement: RegionPlacement) -> MagicEventKind {
    let definition = engine
        .pack
        .id_for_oracle("00000000-0000-4000-8000-000000009972")
        .unwrap();
    let id = engine.state.objects().next_ids_with_limit(1, 100).unwrap()[0];
    MagicEventKind::ObjectCreated {
        object: Box::new(ObjectState {
            id,
            game: engine.state.active_game_id(),
            location: engine.location(zone, Some(PlayerId(1))),
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Virtual {
                    definition,
                    owner: PlayerId(1),
                    kind: VirtualObjectKind::RulesCreated,
                    created_by: engine.state.next_event,
                },
                face: FaceState {
                    face: engine.pack.get(definition).unwrap().default_face,
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: None,
            }),
            role: ObjectRole::ZoneCard,
            keyword_counter_stamps: None,
            counters: BTreeMap::new(),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: engine.state.next_event,
                prior_object: None,
                lineage: ObjectLineageId(u64::from(id.slot)),
            },
            created_at: engine.state.next_timestamp,
            entered_location_at: engine.state.next_timestamp,
        }),
        placement,
    }
}

fn commit(engine: &mut MagicEngine, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 100),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(504)), events);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn create_and_move(engine: &MagicEngine, from: ZoneKind, to: ZoneKind) -> Vec<MagicEventKind> {
    let created = create(engine, from, RegionPlacement::Top);
    let MagicEventKind::ObjectCreated { object, .. } = &created else {
        unreachable!()
    };
    let mut scratch = engine.clone();
    let mut staged = Vec::new();
    let mut transaction = EventTransaction::new(&mut scratch.state, 4);
    crate::game::opening_hands::stage(&mut transaction, &mut staged, created.clone(), RuleTag(504))
        .unwrap();
    transaction.persist_slice();
    let moved = scratch
        .zone_batch(&[ZoneChangeRequest::move_to(
            object.id,
            object.game,
            scratch.location(to, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    vec![created, MagicEventKind::ZoneChanged(moved)]
}

fn apply(base: &MagicEngine, current: &MagicEngine, viewer: PlayerId) -> KnowledgeBatch {
    let batch = current.batches().last().unwrap();
    let mut knowledge = export(
        base,
        viewer,
        ObservationCursor::new(
            scope(viewer),
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap(),
    );
    let records = base
        .capture_recipient_knowledge_batch(viewer, batch)
        .unwrap();
    let header =
        ObservationHeader::for_payload(scope(viewer), knowledge.cursor().record().head, &records)
            .unwrap();
    assert_eq!(knowledge.apply_batch(header, &records), Ok(true));
    let before = knowledge.clone();
    assert_eq!(knowledge.apply_batch(header, &records), Ok(false));
    assert_eq!(knowledge, before);
    let fresh = export(current, viewer, *knowledge.cursor());
    assert!(refines(
        knowledge.hand(PlayerId(1)).unwrap(),
        fresh.hand(PlayerId(1)).unwrap()
    ));
    assert!(refines(
        knowledge.library(PlayerId(1)).unwrap(),
        fresh.library(PlayerId(1)).unwrap()
    ));
    assert!(
        knowledge
            .library(PlayerId(1))
            .unwrap()
            .permits_order(&truth(current, PlayerId(1)))
    );
    records
}

#[test]
fn captures_library_creation_without_exposing_its_insertion_position() {
    for placement in [
        RegionPlacement::Top,
        RegionPlacement::Bottom,
        RegionPlacement::Position(1),
    ] {
        let base = stream(&["9971"; 4]).engine;
        let mut engine = base.clone();
        commit(
            &mut engine,
            vec![create(&base, ZoneKind::Library, placement)],
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let records = apply(&base, &engine, viewer);
            assert_eq!(
                records,
                KnowledgeBatch(vec![KnowledgeRecord::Library {
                    owner: PlayerId(1),
                    change: KnowledgeChange::InsertUnpositioned { disclosed: None },
                }])
            );
            assert_eq!(
                engine
                    .recipient_knowledge_batch(viewer, engine.batches().last().unwrap())
                    .unwrap(),
                records
            );
        }
    }
}

#[test]
fn captures_creation_before_a_later_zone_change_in_the_same_batch() {
    let base = stream(&["9971"; 4]).engine;
    let definition = base
        .pack
        .id_for_oracle("00000000-0000-4000-8000-000000009972")
        .unwrap();
    let mut engine = base.clone();
    commit(
        &mut engine,
        create_and_move(&base, ZoneKind::Hand, ZoneKind::Library),
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let disclosed = (viewer == PlayerId(1)).then_some(definition);
        assert_eq!(
            apply(&base, &engine, viewer),
            KnowledgeBatch(vec![
                KnowledgeRecord::Hand {
                    owner: PlayerId(1),
                    change: KnowledgeChange::Enter { disclosed },
                    library: None,
                },
                KnowledgeRecord::Library {
                    owner: PlayerId(1),
                    change: KnowledgeChange::InsertUnpositioned { disclosed },
                },
                KnowledgeRecord::Hand {
                    owner: PlayerId(1),
                    change: KnowledgeChange::Leave { disclosed },
                    library: None,
                },
            ])
        );
    }
}

#[test]
fn captures_library_creation_then_withdrawal_without_a_final_position_guess() {
    let base = stream(&["9971"; 4]).engine;
    let mut engine = base.clone();
    commit(
        &mut engine,
        create_and_move(&base, ZoneKind::Library, ZoneKind::Hand),
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let records = apply(&base, &engine, viewer);
        assert!(matches!(
            records.0.as_slice(),
            [
                KnowledgeRecord::Library {
                    change: KnowledgeChange::InsertUnpositioned { .. },
                    ..
                },
                KnowledgeRecord::Library {
                    change: KnowledgeChange::WithdrawUnpositioned { .. },
                    ..
                },
                KnowledgeRecord::Hand {
                    library: Some(PlayerId(1)),
                    ..
                },
            ]
        ));
        assert_eq!(
            engine.recipient_knowledge_batch(viewer, engine.batches().last().unwrap()),
            Err(RecipientStreamError::UnsupportedDomain)
        );
    }
}

#[test]
fn rejects_wrong_base_or_corrupt_batch_without_changing_the_source() {
    let base = stream(&["9971"; 4]).engine;
    let mut engine = base.clone();
    commit(
        &mut engine,
        vec![create(&base, ZoneKind::Hand, RegionPlacement::Top)],
    );
    let batch = engine.batches().last().unwrap();
    assert_eq!(
        engine.capture_recipient_knowledge_batch(PlayerId(1), batch),
        Err(RecipientStreamError::UnsupportedDomain)
    );
    assert_eq!(
        base.capture_recipient_knowledge_batch(PlayerId(3), batch),
        Err(RecipientStreamError::InvalidRecipient)
    );
    let source_hash = base.state.canonical_hash();
    let mut corrupt = batch.clone();
    corrupt.state_hash = Hash256::ZERO;
    assert_eq!(
        base.capture_recipient_knowledge_batch(PlayerId(1), &corrupt),
        Err(RecipientStreamError::UnsupportedDomain)
    );
    assert_eq!(base.state.canonical_hash(), source_hash);
    assert_eq!(base.batches().len(), 0);
    apply(&base, &engine, PlayerId(1));
}
