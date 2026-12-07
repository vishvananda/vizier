use super::*;
use crate::game::query::RulesQuery;
use crate::game::tests::instance_isolation::{engine, move_card, select_child};
use crate::state::{Duration, FlowAddress, KnowledgeMask, ObjectReference, RuleTag, RulesSource};

struct Board {
    engine: MagicEngine,
    parent: FlowAddress,
    parent_card: ObjectId,
    child_card: ObjectId,
    parent_hand: ObjectId,
    child_hand: ObjectId,
}

fn board() -> Board {
    let mut engine = engine();
    let parent = engine.state.active_flow_address();
    let cards = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let parent_card = move_card(&mut engine, cards[0], ZoneKind::Battlefield);
    select_child(&mut engine);
    let child_card = move_card(&mut engine, cards[1], ZoneKind::Battlefield);
    let child_hand = move_card(&mut engine, cards[2], ZoneKind::Hand);
    Board {
        engine,
        parent,
        parent_card,
        child_card,
        parent_hand: cards[3],
        child_hand,
    }
}

#[test]
fn projection_does_not_issue_handles_or_source_text_for_parent_objects() {
    let Board {
        mut engine,
        parent,
        parent_card,
        child_card,
        parent_hand,
        child_hand,
    } = board();
    let mut projection = ViewerProjection::new(PlayerId(2), 1);
    assert!(
        engine
            .project_permanent(
                PlayerId(2),
                parent_card,
                &mut projection,
                &mut engine.characteristic_query()
            )
            .is_none()
    );
    assert!(
        engine
            .project_cards(PlayerId(2), &[parent_hand], &mut projection)
            .is_empty()
    );
    for object in [parent_card, parent_hand] {
        assert!(
            engine
                .stack_ability_source(PlayerId(2), &ObjectReference::Live(object), &mut projection)
                .is_none()
        );
        assert!(projection.issued_handle(object).is_none());
    }
    assert!(
        engine
            .stack_ability_source(
                PlayerId(2),
                &ObjectReference::Live(child_card),
                &mut projection
            )
            .is_some()
    );
    assert!(
        engine
            .stack_ability_source(
                PlayerId(2),
                &ObjectReference::Live(child_hand),
                &mut projection
            )
            .is_none()
    );
    assert!(
        engine
            .stack_ability_source(
                PlayerId(1),
                &ObjectReference::Live(child_hand),
                &mut ViewerProjection::new(PlayerId(1), 1)
            )
            .is_some()
    );
    let parent_known = engine
        .state
        .last_known
        .iter()
        .find(|(_, known)| known.game == parent.game)
        .unwrap()
        .0;
    assert!(
        engine
            .stack_ability_source(
                PlayerId(2),
                &ObjectReference::LastKnown(parent_known),
                &mut projection
            )
            .is_none()
    );
    move_card(&mut engine, child_card, ZoneKind::Graveyard);
    let child_known = engine
        .state
        .last_known
        .iter()
        .find(|(_, known)| known.object.id == child_card)
        .unwrap()
        .0;
    assert!(
        engine
            .stack_ability_source(
                PlayerId(2),
                &ObjectReference::LastKnown(child_known),
                &mut projection
            )
            .is_some()
    );
    assert!(
        engine
            .stack_ability_source(
                PlayerId(99),
                &ObjectReference::LastKnown(child_known),
                &mut projection
            )
            .is_none()
    );
    let before = engine.serialization_record();
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), before.clone()).unwrap();
    assert_eq!(engine.project(PlayerId(2)), restored.project(PlayerId(2)));
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn parent_hidden_epoch_changes_do_not_rotate_child_projection_handles() {
    let Board {
        mut engine,
        parent,
        child_card,
        ..
    } = board();
    let mut projection = ViewerProjection::new(PlayerId(1), 1);
    let before = engine.project_with(&mut projection);
    let handle = projection.issued_handle(child_card).unwrap();
    let parent_hand = RulesQuery::for_engine_flow(&engine, parent)
        .unwrap()
        .location(ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .regions
        .get_mut(parent_hand.region)
        .unwrap()
        .identity_epoch += 1;
    assert_eq!(engine.project_with(&mut projection), before);
    assert_eq!(projection.epoch(), 1);
    assert_eq!(projection.resolve(handle), Some(child_card));
    let child = engine.state.active_game_id();
    let child_hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    engine
        .state
        .instances
        .get_mut(child)
        .unwrap()
        .regions
        .get_mut(child_hand.region)
        .unwrap()
        .identity_epoch += 1;
    let _ = engine.project_with(&mut projection);
    assert_eq!(projection.epoch(), 2);
    assert_eq!(projection.resolve(handle), None);
}

#[test]
fn scoped_knowledge_rejects_foreign_objects_and_foreign_durations() {
    let Board {
        mut engine,
        parent,
        parent_card,
        parent_hand,
        child_card,
        child_hand,
    } = board();
    let child = engine.state.active_game_id();
    let events = crate::game::knowledge::objects_mutations(
        engine.rules_query(),
        &RulesSource::Rule(RuleTag(998)),
        &[PlayerId(2)],
        &[child_hand],
    )
    .unwrap();
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(20),
        actor: vizier_core::ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(998)), events),
        crate::MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), child_hand)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert_eq!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), parent_hand),
        KnowledgeMask(0)
    );
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert_eq!(
        parent_query.object_knowledge(PlayerId(2), child_hand),
        KnowledgeMask(0)
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(restored.project(PlayerId(2)), engine.project(PlayerId(2)));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );

    // Query defense against a corrupt grant, not a legal cross-game grant event.
    let grant = &mut engine
        .state
        .instances
        .get_mut(child)
        .unwrap()
        .knowledge
        .viewers
        .get_mut(&PlayerId(2))
        .unwrap()
        .object_grants[0];
    grant.duration = Duration::WhileSource(ObjectReference::Live(parent_card));
    assert_eq!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), child_hand),
        KnowledgeMask(0)
    );
    let grant = &mut engine
        .state
        .instances
        .get_mut(child)
        .unwrap()
        .knowledge
        .viewers
        .get_mut(&PlayerId(2))
        .unwrap()
        .object_grants[0];
    grant.duration = Duration::WhileSource(ObjectReference::Live(child_card));
    assert!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), child_hand)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert!(
        !engine
            .rules_query()
            .has_controlled_player_knowledge(PlayerId(99), PlayerId(1))
    );
}
