use super::*;

#[path = "outside_game_knowledge_tests.rs"]
mod knowledge;

const RING_OF_MARUF: &str = "c79b9187-cbfe-43a0-bdc8-4f7e0d215607";
const DRAW_DEVICE: &str = "00000000-0000-4000-8000-000000000187";
const OUTSIDE_ALPHA: &str = "00000000-0000-4000-8000-000000000188";
const OUTSIDE_BETA: &str = "00000000-0000-4000-8000-000000000189";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"c79b9187-cbfe-43a0-bdc8-4f7e0d215607","name":"Ring of Ma'rûf","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Draw Device","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Draw a card.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000188","name":"Outside Alpha","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000189","name":"Outside Beta","layout":"normal","mana_cost":"{2}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[],"produced_mana":null}"#,
    )
}

fn setup() -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(&cards()).expect("outside-game pack");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let ring_definition = pack.id_for_oracle(RING_OF_MARUF).expect("Ring");
    let draw_definition = pack.id_for_oracle(DRAW_DEVICE).expect("draw device");
    let alpha = pack.id_for_oracle(OUTSIDE_ALPHA).expect("outside alpha");
    let beta = pack.id_for_oracle(OUTSIDE_BETA).expect("outside beta");
    let mut engine = MagicEngine::new_shuffled_playtest_match_with_outside_game(
        MatchId(*b"outside-game-001"),
        [12; 32],
        pack,
        [
            (PlayerId(1), vec![forest, ring_definition, draw_definition]),
            (PlayerId(2), vec![forest, forest, forest]),
        ],
        [(PlayerId(1), vec![alpha, beta]), (PlayerId(2), Vec::new())],
        3,
    )
    .expect("outside-game match");
    let mut setup_driver = Driver::new();
    setup_driver.commit(&mut engine, PlayerId(1), MagicCommand::KeepOpeningHand);
    setup_driver.commit(&mut engine, PlayerId(2), MagicCommand::KeepOpeningHand);
    let old_ring = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, RING_OF_MARUF);
    let old_draw = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DRAW_DEVICE);
    let requests = [(old_ring, ring_definition), (old_draw, draw_definition)].map(|(object, _)| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )
    });
    let batch = engine.zone_batch(&requests).expect("battlefield batch");
    let ring = batch.transitions[0].successors[0].object.id;
    let draw = batch.transitions[1].successors[0].object.id;
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(setup_driver.next_command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(994)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new(), ring, draw)
}

#[test]
fn cost_query_refuses_to_choose_an_unobserved_outside_game_card() {
    crate::game::resolution_evaluation::outside_card::tests::lesson_choice_refuses_an_unobserved_outside_inventory();
    crate::game::resolution_evaluation::outside_card::tests::lesson_candidates_exclude_nonlessons_other_owners_and_cards_in_the_game();
    let (mut engine, _, _, _) = setup();
    let player = PlayerId(2);
    engine
        .install_cost_outside_game_counts(std::collections::BTreeMap::from([(player, 1)]))
        .expect("count-only opponent inventory");
    assert_eq!(
        crate::game::outside_game_replacement::candidates(&engine, player),
        Err(crate::EngineFault::ProgramEvaluation)
    );
    assert_eq!(
        crate::game::outside_game_replacement::candidates(&engine, PlayerId(1))
            .unwrap()
            .len(),
        2
    );
}

fn give_priority(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    for _ in 0..4 {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("priority unavailable")
        };
        if holder == player {
            return;
        }
        driver.commit(engine, holder, MagicCommand::PassPriority);
    }
    panic!("priority did not reach player")
}

#[test]
fn outside_game_draw_replacement_is_private_and_materializes_the_selected_component() {
    crate::game::resolution_evaluation::outside_card::tests::learned_lesson_is_revealed_to_both_players_and_keeps_its_physical_component();
    let (mut engine, mut driver, initial, decision) = pending_choice();
    let player_view = verify_choice_view(&engine, &decision);
    verify_independent_root(&engine);
    verify_selection(&mut engine, &mut driver, &decision, &player_view, initial);
}

fn pending_choice() -> (
    MagicEngine,
    Driver,
    crate::state::MagicState,
    crate::PendingComponentDecision,
) {
    let (mut engine, mut driver, ring, draw) = setup();
    let initial = engine.state.clone();
    give_priority(&mut engine, &mut driver, PlayerId(1));
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: ring,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_window(&mut engine);
    give_priority(&mut engine, &mut driver, PlayerId(1));
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: draw,
                ability_ordinal: 0,
            },
        },
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority after draw activation")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second priority pass")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve replaced draw".to_owned(),
    );
    let MagicOutcome::SuspendedComponent(decision) = outcome else {
        panic!("outside-game choice: {outcome:?}")
    };
    let cursor = engine.in_flight.as_ref().expect("component cursor");
    assert!(matches!(
        cursor.subject,
        crate::game::in_flight::InFlightSubject::SpecialAction(_)
    ));
    assert!(cursor.evaluation.is_none());
    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.candidates.len(), 2);
    assert!(engine.project(PlayerId(1)).component.is_some());
    assert!(engine.project(PlayerId(2)).component.is_none());
    (engine, driver, initial, decision)
}

fn verify_choice_view(
    engine: &MagicEngine,
    decision: &crate::PendingComponentDecision,
) -> crate::PlayerView {
    let chooser_graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("chooser's component continuation");
    let continuation = chooser_graph
        .pending_component_choice
        .as_ref()
        .expect("component continuation");
    assert_eq!(continuation.decision_player, PlayerId(1));
    assert_eq!(continuation.candidates.len(), 2);
    assert_eq!(
        continuation.candidates,
        chooser_graph.recipient_outside_game
    );
    let host_actions = engine.semantic_legal_actions(8).expect("host actions");
    assert!(host_actions.enumeration_complete);
    let (meta, selected) = engine
        .semantic_dispatch(&host_actions.actions[0], ActorId(1), ClientCommandId(999))
        .expect("host component command");
    assert_eq!(
        meta.command_id,
        engine.in_flight.as_ref().unwrap().meta.command_id
    );
    assert_eq!(
        selected,
        decision
            .choose(decision.candidates[0])
            .expect("first choice")
    );
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(1),
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let player_view = engine
        .player_view(
            &mut crate::ViewerProjection::for_player_view(PlayerId(1), 1),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .expect("chooser player view");
    assert_eq!(
        player_view
            .recipient()
            .graph()
            .pending_component_choice
            .as_ref()
            .expect("view continuation")
            .candidates,
        continuation.candidates
    );
    let scoped = player_view
        .view()
        .component
        .as_ref()
        .expect("scoped choice");
    assert_eq!(
        scoped
            .candidates
            .iter()
            .map(|candidate| candidate.component)
            .collect::<Vec<_>>(),
        vec![
            crate::VisibleComponentId::Recipient(1),
            crate::VisibleComponentId::Recipient(2),
        ]
    );
    assert_eq!(
        engine.player_view_component_command(&player_view, 2),
        decision
            .choose(decision.candidates[1])
            .ok_or(crate::PlayerViewError::Scope)
    );
    assert_eq!(
        engine.player_view_component_command(&player_view, 0),
        Err(crate::PlayerViewError::Scope)
    );
    assert_eq!(
        engine.player_view_component_command(&player_view, 3),
        Err(crate::PlayerViewError::Scope)
    );
    let mut leaked = player_view.view().clone();
    leaked.component.as_mut().unwrap().candidates[0].component =
        crate::VisibleComponentId::Host(decision.candidates[0]);
    assert_eq!(
        crate::PlayerView::from_parts(
            engine.card_pack(),
            player_view.match_id(),
            player_view.projection_epoch(),
            leaked,
            player_view.recipient().clone(),
            (
                player_view.text_recipes().clone(),
                player_view.trigger_text_recipes().clone(),
            ),
            player_view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact(
            "decision.component.identity"
        ))
    );
    assert!(
        engine
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph")
            .pending_component_choice
            .is_none()
    );
    player_view
}

fn verify_independent_root(engine: &MagicEngine) {
    // The playtest's unlimited-mana shortcut is not root-admissible. Remove
    // only that setup flag in an independent copy of the suspended position.
    let mut root_source = engine.clone();
    for player in [PlayerId(1), PlayerId(2)] {
        root_source
            .state
            .instances
            .get_mut(root_source.state.root_game)
            .expect("root instance")
            .players
            .get_mut(&player)
            .expect("player")
            .unlimited_mana = false;
    }
    let state_hash = root_source.state.canonical_hash();
    let cursor = root_source.in_flight.as_mut().expect("component cursor");
    cursor.base_state_hash = state_hash;
    cursor.refresh_hash();
    root_source.validate_in_flight().expect("amended cursor");
    let root_graph = root_source
        .semantic_reference_graph(PlayerId(1))
        .expect("root-admissible component graph");
    assert!(
        !root_graph
            .pending_component_choice
            .as_ref()
            .unwrap()
            .requires_enclosing_game
    );
    let root_cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: root_source.match_id().0,
            recipient: PlayerId(1),
            rules: root_source.card_pack().ruleset().hash(),
            content: root_source.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("root cursor");
    let knowledge = root_source
        .recipient_knowledge_export(PlayerId(1), root_cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("root knowledge");
    let main = std::collections::BTreeMap::from([
        (
            PlayerId(1),
            [FOREST, RING_OF_MARUF, DRAW_DEVICE]
                .map(|oracle| root_source.pack.id_for_oracle(oracle).expect("card"))
                .to_vec(),
        ),
        (
            PlayerId(2),
            vec![root_source.pack.id_for_oracle(FOREST).expect("forest"); 3],
        ),
    ]);
    let hypothesis = crate::sample_root_hypothesis(
        root_source.card_pack(),
        &root_graph,
        &knowledge,
        &root_source
            .recipient_hidden_rights(PlayerId(1))
            .expect("rights"),
        &main,
        [58; 32],
    )
    .expect("root hypothesis");
    assert_enclosing_choice_rejected(&root_source, &root_graph, &hypothesis);
    let mut independent = crate::MagicEngine::from_semantic_graph(
        MatchId([59; 16]),
        [60; 32],
        root_source.card_pack().clone(),
        &root_graph,
        &hypothesis,
    )
    .expect("independent component root");
    assert_eq!(
        independent
            .semantic_reference_graph(PlayerId(1))
            .expect("re-exported component graph"),
        root_graph
    );
    let search = crate::HypotheticalPosition::from_engine(independent.clone());
    let answers = search.pending_answers(8).expect("root component answers");
    assert!(answers.complete);
    assert_eq!(
        answers
            .choices
            .iter()
            .map(|answer| answer.kind.clone())
            .collect::<Vec<_>>(),
        root_graph
            .recipient_outside_game
            .iter()
            .copied()
            .map(crate::SemanticDecisionKind::Component)
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        search.fork_after_answer(&answers.choices[0], 100_000),
        Ok(crate::SimulationTransition::Complete { .. })
    ));
    let actions = search.legal_actions(8).expect("component rollout actions");
    assert!(actions.enumeration_complete);
    assert_eq!(
        actions
            .actions
            .iter()
            .map(|action| action.kind.clone())
            .collect::<Vec<_>>(),
        root_graph
            .recipient_outside_game
            .iter()
            .copied()
            .map(crate::SimulationActionKind::ChooseComponent)
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        search.fork_after(&actions.actions[0], 100_000),
        Ok(crate::SimulationTransition::Complete { .. })
    ));
    let decisions = search.decisions(8, 100_000).expect("component decisions");
    assert!(decisions.complete && decisions.exhaustive);
    assert_eq!(decisions.edges.len(), actions.actions.len());
    for (edge, action) in decisions.edges.iter().zip(&actions.actions) {
        assert_eq!(edge.decision.steps, vec![action.clone()]);
        assert!(edge.reached(&search, 100_000).unwrap().is_some());
    }
    let forged = crate::SimulationAction {
        player: PlayerId(1),
        kind: crate::SimulationActionKind::ChooseComponent(
            root_source.pack.id_for_oracle(FOREST).expect("forest"),
        ),
    };
    assert!(search.fork_after(&forged, 100_000).is_err());
    let root_choice = independent
        .project(PlayerId(1))
        .component
        .expect("root component choice");
    let mut root_meta = independent.in_flight.as_ref().expect("root cursor").meta;
    root_meta.player = PlayerId(1);
    root_meta.actor = ActorId(1);
    let root_command = MagicCommand::ChooseComponent {
        decision_id: root_choice.id,
        decision_revision: root_choice.revision,
        component: match root_choice.candidates[0].component {
            crate::VisibleComponentId::Host(component) => component,
            crate::VisibleComponentId::Recipient(_) => panic!("legacy projection"),
        },
    };
    let root_outcome = independent.submit(root_meta, root_command);
    assert!(
        matches!(root_outcome, MagicOutcome::Committed(_)),
        "root must resume the replacement through its own local IDs: {root_outcome:?}"
    );
}

fn assert_enclosing_choice_rejected(
    source: &MagicEngine,
    graph: &crate::SemanticReferenceGraph,
    hypothesis: &crate::SemanticRootHypothesis,
) {
    let mut nested = graph.clone();
    nested
        .pending_component_choice
        .as_mut()
        .unwrap()
        .requires_enclosing_game = true;
    assert!(matches!(
        crate::MagicEngine::from_semantic_graph(
            MatchId([59; 16]),
            [60; 32],
            source.card_pack().clone(),
            &nested,
            hypothesis,
        ),
        Err(crate::SimulationError::UnsupportedProfile)
    ));
}

fn verify_selection(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    decision: &crate::PendingComponentDecision,
    player_view: &crate::PlayerView,
    initial: crate::state::MagicState,
) {
    let chosen = decision.candidates[1];
    driver.commit(
        engine,
        PlayerId(1),
        decision.choose(chosen).expect("component choice"),
    );
    assert_eq!(
        engine.player_view_component_command(player_view, 2),
        Err(crate::PlayerViewError::Scope)
    );
    let own_graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("owner outside-game graph");
    assert_eq!(own_graph.players[0].outside_game, 1);
    assert_eq!(own_graph.recipient_outside_game.len(), 1);
    assert_eq!(
        own_graph.recipient_outside_game[0],
        engine
            .component_definition(decision.candidates[0])
            .expect("remaining card")
    );
    let opponent_graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent outside-game graph");
    assert!(opponent_graph.recipient_outside_game.is_empty());
    assert_eq!(opponent_graph.players[0].outside_game, 1);
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(1),
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let knowledge = engine
        .recipient_knowledge_export(PlayerId(1), cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("knowledge");
    let main = std::collections::BTreeMap::from([
        (
            PlayerId(1),
            [FOREST, RING_OF_MARUF, DRAW_DEVICE, OUTSIDE_BETA]
                .map(|oracle| engine.pack.id_for_oracle(oracle).expect("card"))
                .to_vec(),
        ),
        (
            PlayerId(2),
            vec![engine.pack.id_for_oracle(FOREST).expect("forest"); 3],
        ),
    ]);
    let mut hypothesis = crate::sample_root_hypothesis(
        engine.card_pack(),
        &own_graph,
        &knowledge,
        &engine.recipient_hidden_rights(PlayerId(1)).expect("rights"),
        &main,
        [51; 32],
    )
    .expect("sideboard-adjusted hypothesis");
    hypothesis
        .outside_game
        .insert(PlayerId(1), own_graph.recipient_outside_game.clone());
    assert_eq!(
        hypothesis.outside_game[&PlayerId(1)],
        own_graph.recipient_outside_game
    );
    assert_eq!(
        hypothesis.hands[&PlayerId(1)]
            .iter()
            .filter(|card| **card == engine.component_definition(chosen).expect("chosen card"))
            .count(),
        1,
    );
    assert!(
        own_graph.players.iter().any(|player| player.unlimited_mana),
        "this playtest fixture cannot prove independent root reconstruction"
    );
    assert!(
        !engine
            .player(PlayerId(1))
            .expect("player one")
            .outside_game
            .contains(&chosen)
    );
    let component = engine
        .state
        .components
        .get(chosen)
        .expect("chosen component");
    let object = component.current_object.expect("materialized hand object");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .contains(&object)
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("outside-game replay"),
        engine.state
    );

    assert_duplicate_materialization_rejected(engine, driver, object);
}

fn assert_duplicate_materialization_rejected(
    engine: &mut MagicEngine,
    driver: &Driver,
    object: ObjectId,
) {
    let before_invalid_creation = engine.state.clone();
    let mut duplicate = engine
        .state
        .objects()
        .get(object)
        .expect("materialized object")
        .clone();
    duplicate.id = engine
        .state
        .objects()
        .next_ids_with_limit(1, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .expect("duplicate identity")[0];
    let rejected = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(driver.next_command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(992)),
        vec![MagicEventKind::ObjectCreated {
            object: Box::new(duplicate),
            placement: RegionPlacement::Top,
        }],
    );
    assert!(matches!(rejected, MagicOutcome::Faulted(_)), "{rejected:?}");
    assert_eq!(engine.state, before_invalid_creation);
}
