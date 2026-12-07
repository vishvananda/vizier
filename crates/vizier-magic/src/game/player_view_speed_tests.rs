//! Source-less speed abilities use typed graph facts, including mixed queues.
use super::*;
use crate::state::{InherentAbilityKind, PendingTriggerOrigin, PlayerSpeed, ZoneKind};
use crate::{SemanticQueuedTrigger, SemanticRootHypothesis};

fn rebuild(
    engine: &MagicEngine,
    view: &PlayerView,
) -> (MagicEngine, BTreeMap<AnalysisHandle, vizier_core::ObjectId>) {
    let graph = view.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..SemanticRootHypothesis::default()
    };
    for player in &graph.players {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player.id)))
                .iter()
                .map(|object| engine.card_definition(*object).unwrap())
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player.id, library);
        hypothesis.hands.insert(
            player.id,
            if player.id == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                cards(ZoneKind::Hand)
            },
        );
    }
    MagicEngine::from_semantic_graph_with_bindings(
        MatchId([83; 16]),
        [83; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    )
    .expect("independent speed root")
}

#[test]
fn source_less_speed_stack_has_the_same_player_view_and_resolution() {
    let (mut engine, mut driver, _) = crate::game::speed_tests::board();
    crate::game::speed_tests::lose(&mut engine, &mut driver, PlayerId(2));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let view = player_view(&engine, &mut projection).expect("speed player view");
        let graph = view.recipient().graph();
        assert_eq!(graph.stack.len(), 1);
        let entry = &graph.stack[0];
        assert!(entry.spell.is_none());
        let inherent = entry
            .references
            .inherent
            .as_ref()
            .expect("typed player ability");
        assert_eq!(inherent.controller, PlayerId(1));
        assert_eq!(inherent.kind, InherentAbilityKind::IncreaseSpeed);
        assert!(entry.references.valid_inherent_shape());
        assert!(!view.text_recipes().contains_key(&entry.object.0));
        assert!(!inherent.rules_text().is_empty());
        assert!(view.view().stack[0].rules_text.is_empty());
        assert!(!view.view().stack[0].rules_text_complete);
        let (mut root, root_bindings) = rebuild(&engine, &view);
        let root_stack = root
            .rules_query()
            .object(root_bindings[&entry.object])
            .unwrap();
        let crate::state::ObjectRole::InherentAbility(ability) = &root_stack.role else {
            panic!("bound source-less ability");
        };
        assert_eq!(ability.controller, inherent.controller);
        assert_eq!(ability.kind, inherent.kind);
        // Canonical exports use their own handles; the presentation handles
        // above must be resolved through the retained reconstruction bindings.
        assert_eq!(
            root.semantic_reference_graph(viewer).unwrap(),
            engine.semantic_reference_graph(viewer).unwrap()
        );
        let mut root_driver = crate::game::test_support::Driver::new();
        root_driver.next_command = driver.next_command;
        root_driver.resolve(&mut root);
        assert_eq!(root.player(PlayerId(1)).unwrap().speed.value, 2);
        assert!(root.stack_objects().is_empty());
        assert!(
            root.player(PlayerId(1))
                .unwrap()
                .speed
                .triggered_turn
                .is_some()
        );
        let mut forged = view.view().clone();
        forged.stack[0].controller = PlayerId(2);
        assert_eq!(
            bindings::validate(&forged, graph),
            Err(PlayerViewError::InconsistentFact("stack.inherent"))
        );
    }
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().speed.value, 2);
}

#[test]
fn mixed_card_and_source_less_trigger_order_round_trips() {
    use crate::game::in_flight::{InFlightAction, InFlightStage};
    let mut engine = crate::game::tests::trigger_order::prepared_for_recipient_root(400);
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let turn = engine.active_flow().turn.turn;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .speed = PlayerSpeed {
        value: 1,
        triggered_turn: Some(turn),
    };
    let trigger = &mut engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .flows
        .get_mut(flow)
        .unwrap()
        .pending_triggers[1];
    trigger.origin = PendingTriggerOrigin::Inherent(InherentAbilityKind::IncreaseSpeed);
    trigger.captured.clear();
    let previous = engine.in_flight.as_ref().unwrap();
    let InFlightStage::TriggerOrder { candidates } = &previous.stage else {
        panic!("ordering cursor")
    };
    engine.in_flight = Some(
        InFlightAction::for_trigger_order(
            &engine.state,
            previous.meta,
            PlayerId(1),
            candidates.clone(),
        )
        .unwrap(),
    );
    engine.validate_in_flight().unwrap();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let view = player_view(&engine, &mut projection).expect("mixed trigger player view");
    let order = view.view().trigger_order.as_ref().unwrap();
    assert_eq!(order.candidates.len(), 2);
    assert!(order.candidates[1].ability.is_none());
    assert!(order.candidates[1].source.is_none());
    assert!(order.candidates[1].rules_text.is_empty());
    assert!(!order.candidates[1].rules_text_complete);
    assert_eq!(view.trigger_text_recipes().len(), 1);
    assert!(matches!(
        view.recipient()
            .graph()
            .pending_trigger_order
            .as_ref()
            .unwrap()
            .queued[1],
        SemanticQueuedTrigger::Inherent(_)
    ));
    let (root, _) = rebuild(&engine, &view);
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1)).unwrap(),
        *view.recipient().graph()
    );
    assert_eq!(
        root.pending_trigger_order_decision()
            .unwrap()
            .candidates
            .len(),
        2
    );
    let mut forged = view.view().clone();
    forged.trigger_order.as_mut().unwrap().candidates[1].ability = order.candidates[0].ability;
    assert_eq!(
        bindings::validate(&forged, view.recipient().graph()),
        Err(PlayerViewError::InconsistentFact(
            "decision.trigger_order.options"
        ))
    );
}
