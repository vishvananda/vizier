use super::*;
use crate::ViewerProjection;
use crate::game::knowledge::{ObjectKnowledgeSpec, objects_mutations_with};
use crate::state::{Duration, KnowledgeMask, ObjectReference, RuleTag, RulesSource};

fn library(engine: &MagicEngine) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
        .to_vec()
}

fn remember(setup: &mut SemanticSetup, cards: &[ObjectId], spec: &ObjectKnowledgeSpec) {
    let events = objects_mutations_with(
        setup.engine().rules_query(),
        &RulesSource::Rule(RuleTag(104)),
        &[PlayerId(1)],
        cards,
        spec,
    )
    .unwrap();
    setup.stage(events).unwrap();
}

pub(super) fn commit(engine: &mut MagicEngine, event: MagicEventKind) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(104)), vec![event]),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn semantic_setup_memory_is_recipient_scoped_and_shuffle_revokes_identity() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let cards = library(setup.engine());
    remember(
        &mut setup,
        &cards[..1],
        &ObjectKnowledgeSpec::SELECTED_POSITION,
    );
    let mut engine = setup.finish().unwrap();
    let query = engine.rules_query();
    assert_eq!(
        query.object_knowledge(PlayerId(1), cards[0]),
        ObjectKnowledgeSpec::SELECTED_POSITION.facts
    );
    assert_eq!(
        query.object_knowledge(PlayerId(1), cards[1]),
        KnowledgeMask(0)
    );
    assert_eq!(
        query.object_knowledge(PlayerId(2), cards[0]),
        KnowledgeMask(0)
    );
    let mut projection = ViewerProjection::new(PlayerId(1), 1);
    let _ = engine.project_with(&mut projection);
    let known = projection.issued_handle(cards[0]).unwrap();
    assert!(projection.issued_handle(cards[1]).is_none());
    let mut other = ViewerProjection::new(PlayerId(2), 1);
    let _ = engine.project_with(&mut other);
    assert!(other.issued_handle(cards[0]).is_none());

    let event = crate::game::shuffle::library_event(&engine.state, PlayerId(2)).unwrap();
    commit(&mut engine, event);
    let _ = engine.project_with(&mut projection);
    assert_eq!(projection.resolve(known), None);
    assert_eq!(
        engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
        KnowledgeMask(0)
    );

    // Relearning the same local object after concealment cannot revive its handle.
    let events = objects_mutations_with(
        engine.rules_query(),
        &RulesSource::Rule(RuleTag(104)),
        &[PlayerId(1)],
        &cards[..1],
        &ObjectKnowledgeSpec::SELECTED_POSITION,
    )
    .unwrap();
    for event in events {
        commit(&mut engine, event);
    }
    let _ = engine.project_with(&mut projection);
    let relearned = projection.issued_handle(cards[0]).unwrap();
    assert_ne!(relearned, known);
    assert_eq!(projection.resolve(known), None);
}

#[test]
fn semantic_setup_memory_keeps_source_lifetime_through_departure() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let source = place(&mut setup, 971, 0);
    let cards = library(setup.engine());
    let spec = ObjectKnowledgeSpec {
        facts: KnowledgeMask(KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0),
        duration: Duration::WhileSource(ObjectReference::Live(source)),
    };
    remember(&mut setup, &cards[..1], &spec);
    let mut engine = setup.finish().unwrap();
    assert_eq!(
        engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
        spec.facts
    );
    let record = engine.serialization_record();
    let restored = MagicEngine::from_serialization_record(engine.pack.clone(), record).unwrap();
    assert_eq!(
        restored
            .rules_query()
            .object_knowledge(PlayerId(1), cards[0]),
        spec.facts
    );
    let original_role = engine.rules_query().object(source).unwrap().role.clone();
    let request = ZoneChangeRequest::move_to(
        source,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    commit(&mut engine, MagicEventKind::ZoneChanged(batch));
    assert_ne!(successor, source);
    assert!(engine.rules_query().object(successor).is_some());
    assert_eq!(
        engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
        KnowledgeMask(0)
    );
    let request = ZoneChangeRequest::move_to(
        successor,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        original_role,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let returned = batch.transitions[0].successors[0].object.id;
    commit(&mut engine, MagicEventKind::ZoneChanged(batch));
    assert_ne!(returned, source);
    assert!(engine.rules_query().object(returned).is_some());
    assert_eq!(
        engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
        KnowledgeMask(0)
    );
}

#[test]
fn known_library_member_without_position_has_no_ordered_view_row() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let cards = library(setup.engine());
    remember(
        &mut setup,
        &cards[..1],
        &ObjectKnowledgeSpec {
            facts: KnowledgeMask(KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0),
            duration: Duration::Permanent,
        },
    );
    let engine = setup.finish().unwrap();
    assert!(
        engine
            .retained_recipient_definition(PlayerId(1), cards[0])
            .is_some()
    );
    let view = engine.project(PlayerId(1));
    let zone = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .expect("opponent library");
    assert_eq!(zone.count, u32::try_from(cards.len()).unwrap());
    assert!(zone.cards.is_empty(), "membership cannot disclose position");
}

#[test]
fn top_public_library_card_has_a_positioned_player_view_row() {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use crate::state::VisibilityPolicy;

    let mut engine = fresh();
    let owner = PlayerId(2);
    let viewer = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(owner)).region;
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .regions
        .get_mut(library)
        .unwrap()
        .visibility = VisibilityPolicy::TopPublic;
    let top = *engine
        .objects_in(engine.location(ZoneKind::Library, Some(owner)))
        .last()
        .unwrap();
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap();
    let graph = view.recipient().graph();
    assert_eq!(graph.visible_library.len(), 1);
    assert_eq!(graph.visible_library[0].depth, 0);
    assert_eq!(
        graph.visible_library[0].definition,
        engine.card_definition(top).unwrap()
    );
}

#[test]
fn semantic_setup_knowledge_uses_structural_validation_and_rollback() {
    for facts in [
        KnowledgeMask(0),
        KnowledgeMask::DEFINITION,
        KnowledgeMask(u16::MAX),
    ] {
        let mut setup = SemanticSetup::new(fresh()).unwrap();
        let cards = library(setup.engine());
        let before = setup.engine().serialization_record();
        let events = objects_mutations_with(
            setup.engine().rules_query(),
            &RulesSource::Rule(RuleTag(104)),
            &[PlayerId(1)],
            &cards[..1],
            &ObjectKnowledgeSpec {
                facts,
                duration: Duration::Permanent,
            },
        )
        .unwrap();
        assert!(matches!(
            setup.stage(events),
            Err(SemanticSetupError::InvalidState(_))
        ));
        assert_eq!(setup.engine().serialization_record(), before);
        assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
    }
}

#[test]
fn semantic_setup_temporary_memory_expires_during_normal_turn_progression() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let cards = library(setup.engine());
    let engine = setup.engine();
    let turn = engine.active_flow().turn.turn;
    let spec = ObjectKnowledgeSpec {
        facts: ObjectKnowledgeSpec::SELECTED_POSITION.facts,
        duration: Duration::UntilEndOfTurn(crate::state::TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn,
        }),
    };
    remember(&mut setup, &cards[..1], &spec);
    let mut engine = setup.finish().unwrap();
    for _ in 0..64 {
        assert_eq!(
            engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
            spec.facts
        );
        let (holder, command) = crate::game::test_support::empty_board_command(&engine);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(engine.state.revision.0 + 1000),
            actor: ActorId(u64::from(holder.0)),
            player: holder,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        if engine.active_flow().turn.turn != turn {
            assert_eq!(
                engine.rules_query().object_knowledge(PlayerId(1), cards[0]),
                KnowledgeMask(0)
            );
            return;
        }
    }
    panic!("ordinary passes must advance the turn");
}
