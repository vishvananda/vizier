use super::*;

const SANCTUARY: &str = "7d1769d0-d942-45b3-a31c-2bbe45e68661";
const FLYER: &str = "00000000-0000-4000-8000-000000000231";
const ISLANDWALKER: &str = "00000000-0000-4000-8000-000000000232";
const DRAW_TWO: &str = "00000000-0000-4000-8000-000000000233";
const DRAW_DENIAL: &str = "00000000-0000-4000-8000-000000000234";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"7d1769d0-d942-45b3-a31c-2bbe45e68661","name":"Island Sanctuary","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000231","name":"Test Flyer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bird","oracle_text":"Flying","power":"2","toughness":"2","keywords":["Flying"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000232","name":"Test Islandwalker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Merfolk","oracle_text":"Islandwalk","power":"2","toughness":"2","keywords":["Landwalk","Islandwalk"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000233","name":"Test Inspiration","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player draws two cards.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000234","name":"Test Revealed Draw Denial","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"Players play with their hands revealed.\nIf a player would draw a card, they reveal it instead. Then any other player may pay 3 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.","keywords":[],"produced_mana":null}"#,
    )
}

struct SanctuarySetup {
    engine: MagicEngine,
    initial: crate::state::MagicState,
    driver: Driver,
    sanctuary: ObjectId,
    vanilla: ObjectId,
    flyer: ObjectId,
    islandwalker: ObjectId,
    draw_spell: Option<ObjectId>,
}

fn setup(draw_spell: bool) -> SanctuarySetup {
    setup_with_denial(draw_spell, false)
}

fn setup_with_denial(draw_spell: bool, denial: bool) -> SanctuarySetup {
    let source = cards();
    let mut first = vec![BEARS, FLYER, ISLANDWALKER];
    if denial {
        first.push(DRAW_DENIAL);
    }
    let second = if draw_spell {
        vec![SANCTUARY, DRAW_TWO]
    } else {
        vec![SANCTUARY]
    };
    let (mut engine, _, driver, first, second) =
        setup_battlefield(MatchId(*b"sanctuary-test01"), &source, &first, &second);
    let draw_spell = if draw_spell {
        move_to_zone(
            &mut engine,
            second[1],
            ZoneKind::Hand,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            900,
        );
        Some(object_in(
            &engine,
            Some(PlayerId(2)),
            ZoneKind::Hand,
            DRAW_TWO,
        ))
    } else {
        None
    };
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    SanctuarySetup {
        initial: engine.state.clone(),
        engine,
        driver,
        sanctuary: second[0],
        vanilla: first[0],
        flyer: first[1],
        islandwalker: first[2],
        draw_spell,
    }
}

fn begin_draw(engine: &mut MagicEngine, driver: &mut Driver) -> crate::PendingReplacementDecision {
    driver.finish_turn(engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "begin draw step".to_owned(),
    );
    let MagicOutcome::SuspendedReplacement(decision) = outcome else {
        panic!("draw replacement: {outcome:?}")
    };
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    decision
}

fn answer(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    decision: &crate::PendingReplacementDecision,
    option: u32,
) -> MagicOutcome {
    let command = decision.choose(option).expect("draw answer");
    let meta = driver.meta(engine, decision.player);
    engine.submit(meta, command)
}

fn keep_revealed_turn_draw(engine: &mut MagicEngine, driver: &mut Driver) {
    let turn_draw = begin_draw(engine, driver);
    assert_eq!(turn_draw.player, PlayerId(1));
    let outcome = answer(engine, driver, &turn_draw, 0);
    let MagicOutcome::SuspendedReplacement(sanctuary) = outcome else {
        panic!("declining denial leaves the draw replacement available: {outcome:?}");
    };
    assert_eq!(sanctuary.player, PlayerId(2));
    let [skip_draw] = sanctuary.options.as_slice() else {
        panic!("one Island Sanctuary replacement");
    };
    assert_eq!(skip_draw.kind, crate::ReplacementChoiceKind::SkipDraw);
    let outcome = answer(engine, driver, &sanctuary, 0);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "keep turn draw: {outcome:?}"
    );
    driver.next_command += 1;
}

fn recipient_player_view(engine: &MagicEngine, viewer: PlayerId) -> crate::PlayerView {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};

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
    .expect("cursor");
    engine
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
        .expect("player view")
}

fn assert_view_feature_parity(engine: &MagicEngine, view: &crate::PlayerView) {
    let viewer = view.view().viewer;
    let encoder = crate::bot_search::features::Encoder::new(engine.card_pack());
    let mut from_view = encoder
        .slots_from_player_view(view, viewer)
        .expect("view-root features");
    let mut from_engine = encoder.slots(&engine.evaluation_observation(viewer), viewer);
    from_view.sort_unstable();
    from_engine.sort_unstable();
    assert_eq!(from_view, from_engine);
}

fn independent_root(
    engine: &MagicEngine,
    graph: &crate::SemanticReferenceGraph,
    marker: u8,
) -> MagicEngine {
    MagicEngine::from_semantic_graph_with_bindings(
        MatchId([marker; 16]),
        [marker; 32],
        engine.pack.clone(),
        graph,
        &crate::game::test_support::recipient_truth(engine, graph),
    )
    .expect("independent draw root")
    .0
}

fn root_answer_meta(root: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: root.match_id(),
        command_id: vizier_core::ClientCommandId(1),
        actor: vizier_core::ActorId(u64::from(player.0)),
        player,
        base_revision: root.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

#[test]
fn first_draw_replacement_rebinds_from_the_recipient_view() {
    use crate::game::test_support::recipient_truth;

    let mut setup = setup(false);
    let decision = begin_draw(&mut setup.engine, &mut setup.driver);
    let viewer = PlayerId(2);
    let view = recipient_player_view(&setup.engine, viewer);
    let graph = view.recipient().graph().clone();
    let pending = graph
        .pending_draw_replacement
        .as_ref()
        .expect("first draw replacement continuation");
    assert_eq!(pending.draw_player, viewer);
    assert_eq!(pending.decision_player, viewer);
    assert_eq!(pending.options.len(), 1);
    assert!(graph.visible_other_hands.is_empty());
    assert!(graph.revealed_draw.is_none());
    let opponent = setup
        .engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_draw_replacement.is_none());
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([205; 16]),
        [205; 32],
        setup.engine.pack.clone(),
        &graph,
        &recipient_truth(&setup.engine, &graph),
    )
    .expect("independent draw replacement root");
    assert_eq!(
        recipient_player_view(&root, viewer).recipient().graph(),
        &graph
    );
    let mut forged = graph.clone();
    forged
        .pending_draw_replacement
        .as_mut()
        .expect("continuation")
        .options[0] = graph
        .battlefield
        .iter()
        .find(|row| row.handle != pending.options[0])
        .expect("other permanent")
        .handle;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([206; 16]),
            [206; 32],
            setup.engine.pack.clone(),
            &forged,
            &recipient_truth(&setup.engine, &forged),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let actual = answer(&mut setup.engine, &mut setup.driver, &decision, 1);
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    let root_decision = root.pending_replacement_decision().expect("root decision");
    let root_meta = MagicCommandMeta {
        match_id: root.match_id(),
        command_id: vizier_core::ClientCommandId(1),
        actor: vizier_core::ActorId(u64::from(viewer.0)),
        player: viewer,
        base_revision: root.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let hypothetical = root.submit(root_meta, root_decision.choose(1).expect("skip draw"));
    assert!(
        matches!(hypothetical, MagicOutcome::Committed(_)),
        "{hypothetical:?}"
    );
    assert_eq!(
        recipient_player_view(&root, viewer).recipient().graph(),
        recipient_player_view(&setup.engine, viewer)
            .recipient()
            .graph()
    );
}

#[test]
fn multiple_draw_replacements_keep_issued_source_ids_after_rebinding() {
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId([207; 16]), &cards(), &[], &[SANCTUARY, SANCTUARY]);
    let decision = begin_draw(&mut engine, &mut driver);
    assert_eq!(decision.options.len(), 2);
    let viewer = PlayerId(2);
    let mut graph = recipient_player_view(&engine, viewer)
        .recipient()
        .graph()
        .clone();
    // Root allocation follows row placement, while the issued option labels
    // follow the original decision. Permuting placement must not swap them.
    graph.battlefield.reverse();
    let hypothesis = crate::game::test_support::recipient_truth(&engine, &graph);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([208; 16]),
        [208; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("two-source root");
    let expected = &graph.pending_draw_replacement.as_ref().unwrap().options;
    let rebuilt = root.pending_replacement_decision().unwrap();
    for (index, option) in rebuilt.options.iter().enumerate() {
        assert_eq!(option.id as usize, index + 1);
        assert_eq!(option.source, Some(bindings[&expected[index]]));
    }
    for id in 0..=2 {
        let mut actual = engine.clone();
        let mut rebound = root.clone();
        let mut meta = root_answer_meta(&actual, viewer);
        meta.command_id = actual.in_flight.as_ref().unwrap().meta.command_id;
        let outcome = actual.submit(meta, decision.choose(id).unwrap());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let meta = root_answer_meta(&rebound, viewer);
        let outcome = rebound.submit(meta, rebuilt.choose(id).unwrap());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(
            actual
                .objects_in(actual.location(ZoneKind::Hand, Some(viewer)))
                .len(),
            rebound
                .objects_in(rebound.location(ZoneKind::Hand, Some(viewer)))
                .len()
        );
        if id != 0 {
            let expected_source = bindings[&expected[id as usize - 1]];
            let effect = rebound.state.active_effects().find_map(|(_, effect)| {
                matches!(&effect.kind, crate::state::EffectKind::Query(query) if query.query == crate::game::skip_replacement::ISLAND_SANCTUARY_ATTACK_RESTRICTION).then_some(effect)
            }).expect("chosen sanctuary effect");
            assert_eq!(
                effect.source,
                crate::state::RulesSource::Object(crate::state::ObjectReference::Live(
                    expected_source
                ))
            );
        }
    }
    for duplicate in [false, true] {
        let mut invalid = graph.clone();
        let options = &mut invalid.pending_draw_replacement.as_mut().unwrap().options;
        if duplicate {
            options[1] = options[0];
        } else {
            options.pop();
        }
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([209; 16]),
                [209; 32],
                engine.pack.clone(),
                &invalid,
                &hypothesis,
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
    }
}

#[test]
fn skipped_draw_creates_a_source_independent_attack_restriction() {
    let SanctuarySetup {
        mut engine,
        initial,
        mut driver,
        sanctuary,
        vanilla,
        flyer,
        islandwalker,
        ..
    } = setup(false);
    let library_before = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
        .len();
    let failed_before = engine.player(PlayerId(2)).unwrap().failed_draw_attempts;
    let decision = begin_draw(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Draw));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
            .len(),
        library_before
    );
    assert_eq!(
        engine.player(PlayerId(2)).unwrap().failed_draw_attempts,
        failed_before
    );
    assert_eq!(engine.state.effects().len(), 1);

    move_to_zone(
        &mut engine,
        sanctuary,
        ZoneKind::Graveyard,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    assert!(!engine.can_attack_defender(vanilla, PlayerId(1), PlayerId(2)));
    assert!(engine.can_attack_defender(flyer, PlayerId(1), PlayerId(2)));
    assert!(engine.can_attack_defender(islandwalker, PlayerId(1), PlayerId(2)));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn declining_draw_replacement_draws_normally() {
    let SanctuarySetup {
        mut engine,
        initial,
        mut driver,
        ..
    } = setup(false);
    let hand_before = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
        .len();
    let decision = begin_draw(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 0);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        hand_before + 1
    );
    assert!(engine.state.effects().is_empty());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn skipping_with_an_empty_library_is_not_a_failed_draw_attempt() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        ..
    } = setup(false);
    let library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let card = *engine.objects_in(library).last().expect("library card");
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Hand,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        901,
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    let failed_before = engine.player(PlayerId(2)).unwrap().failed_draw_attempts;
    let decision = begin_draw(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.player(PlayerId(2)).unwrap().failed_draw_attempts,
        failed_before
    );
    assert!(
        !engine
            .batches()
            .last()
            .unwrap()
            .events
            .iter()
            .any(|event| { matches!(event.kind, MagicEventKind::CardsDrawn { .. }) })
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn each_draw_in_one_effect_gets_an_independent_choice_without_stacking_restrictions() {
    let SanctuarySetup {
        mut engine,
        initial,
        mut driver,
        draw_spell,
        ..
    } = setup(true);
    let mandatory = begin_draw(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &mandatory, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;

    driver.cast_target(
        &mut engine,
        PlayerId(2),
        draw_spell.expect("draw spell"),
        Target::Player(PlayerId(2)),
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve draw two".to_owned(),
    );
    let MagicOutcome::SuspendedReplacement(first) = outcome else {
        panic!("first effect draw: {outcome:?}")
    };
    let graph = recipient_player_view(&engine, PlayerId(2))
        .recipient()
        .graph()
        .clone();
    assert!(
        graph
            .pending_draw_replacement
            .as_ref()
            .is_some_and(|pending| pending.stack_object.is_some()),
        "the first resolving-spell draw needs a bound continuation"
    );
    let mut forged = graph.clone();
    forged
        .pending_draw_replacement
        .as_mut()
        .expect("draw continuation")
        .stack_object = None;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([208; 16]),
            [208; 32],
            engine.pack.clone(),
            &forged,
            &crate::game::test_support::recipient_truth(&engine, &forged),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let mut root = independent_root(&engine, &graph, 207);
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        &graph
    );
    let revision = engine.state.revision;
    let outcome = answer(&mut engine, &mut driver, &first, 1);
    let MagicOutcome::SuspendedReplacement(second) = outcome else {
        panic!("second effect draw: {outcome:?}")
    };
    let second_graph = recipient_player_view(&engine, PlayerId(2))
        .recipient()
        .graph()
        .clone();
    let second_pending = second_graph
        .pending_draw_replacement
        .as_ref()
        .expect("later draw continuation");
    assert_eq!(second_pending.occurrence, 1);
    assert_eq!(second_pending.prior.len(), 1);
    assert_eq!(second_pending.prior[0].occurrence, 0);
    assert!(second_pending.prior[0].source.is_some());
    let mut forged_prior = second_graph.clone();
    forged_prior
        .pending_draw_replacement
        .as_mut()
        .expect("draw continuation")
        .prior[0]
        .occurrence = 1;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([210; 16]),
            [210; 32],
            engine.pack.clone(),
            &forged_prior,
            &crate::game::test_support::recipient_truth(&engine, &forged_prior),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let mut later_root = independent_root(&engine, &second_graph, 209);
    assert_eq!(
        recipient_player_view(&later_root, PlayerId(2))
            .recipient()
            .graph(),
        &second_graph
    );
    let root_first = root
        .pending_replacement_decision()
        .expect("root first draw");
    let root_meta = root_answer_meta(&root, PlayerId(2));
    let root_outcome = root.submit(root_meta, root_first.choose(1).expect("skip first"));
    assert!(
        matches!(root_outcome, MagicOutcome::SuspendedReplacement(_)),
        "{root_outcome:?}"
    );
    let root_second = root
        .pending_replacement_decision()
        .expect("root second draw");
    assert_eq!(root_second.player, second.player);
    assert_eq!(root_second.options.len(), second.options.len());
    assert_eq!(
        root_second
            .options
            .iter()
            .map(|option| option
                .source
                .and_then(|source| root.card_definition(source)))
            .collect::<Vec<_>>(),
        second
            .options
            .iter()
            .map(|option| option
                .source
                .and_then(|source| engine.card_definition(source)))
            .collect::<Vec<_>>()
    );
    let root_final = root.submit(root_meta, root_second.choose(0).expect("keep second"));
    assert!(
        matches!(root_final, MagicOutcome::Committed(_)),
        "{root_final:?}"
    );
    let later_second = later_root
        .pending_replacement_decision()
        .expect("later root decision");
    let later_meta = root_answer_meta(&later_root, PlayerId(2));
    let later_final = later_root.submit(later_meta, later_second.choose(0).expect("keep second"));
    assert!(
        matches!(later_final, MagicOutcome::Committed(_)),
        "{later_final:?}"
    );
    assert_eq!(engine.state.revision, revision, "no partial draw committed");
    let outcome = answer(&mut engine, &mut driver, &second, 0);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
    assert_eq!(
        recipient_player_view(&later_root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
    driver.next_command += 1;
    assert_eq!(engine.state.effects().len(), 1);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

fn stock_second_player_library(engine: &mut MagicEngine, command_base: u64, count: usize) {
    let forest = engine
        .pack
        .id_for_oracle(FOREST)
        .expect("forest definition");
    let extra_draws = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(PlayerId(2))
                && engine.card_definition(*object) == Some(forest)
        })
        .take(count)
        .collect::<Vec<_>>();
    assert_eq!(extra_draws.len(), count);
    for (index, object) in extra_draws.into_iter().enumerate() {
        move_to_zone(
            engine,
            object,
            ZoneKind::Library,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            command_base + u64::try_from(index).expect("small library"),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

fn assert_two_revealed_draws(view: &crate::PlayerView) {
    let graph = view.recipient().graph();
    assert_eq!(graph.prior_revealed_draws.len(), 1);
    let current = graph.revealed_draw.as_ref().expect("current reveal");
    assert_ne!(graph.prior_revealed_draws[0].handle, current.handle);
    assert_eq!(graph.prior_revealed_draws[0].depth, 0);
    assert_eq!(current.depth, 1);
    let library = view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(current.owner))
        .expect("revealed library");
    assert_eq!(library.cards.len(), 2);
    let mut forged = graph.clone();
    forged.prior_revealed_draws[0].depth = u32::MAX;
    assert_eq!(
        crate::RecipientCheckpoint::new(
            view.recipient().knowledge().clone(),
            forged,
            view.recipient().rights().clone(),
        ),
        Err(crate::RecipientCheckpointError::RevealedDraw)
    );
}

fn assert_committed_revealed_top(
    engine: &MagicEngine,
    viewer: PlayerId,
    definition: vizier_content_magic::CardDefId,
) {
    let view = recipient_player_view(engine, viewer);
    let library = view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .expect("drawing player's library");
    assert_eq!(library.count, 1);
    assert_eq!(library.cards.len(), 1);
    assert_eq!(library.cards[0].definition, definition);
    let graph = view.recipient().graph();
    assert_eq!(graph.visible_library.len(), 1);
    assert_eq!(graph.visible_library[0].handle.0, library.cards[0].handle);
    assert_eq!(graph.visible_library[0].depth, 0);
    let known = view
        .recipient()
        .knowledge()
        .library(PlayerId(2))
        .expect("library knowledge")
        .record();
    assert_eq!(known.positions.get(&0), Some(&definition));
    let mut forged = graph.clone();
    forged.visible_library[0].depth = 1;
    assert_eq!(
        crate::RecipientCheckpoint::new(
            view.recipient().knowledge().clone(),
            forged,
            view.recipient().rights().clone(),
        ),
        Err(crate::RecipientCheckpointError::RevealedDraw)
    );
}

fn assert_sampled_visible_private_rows(
    engine: &MagicEngine,
    view: &crate::PlayerView,
    graph: &crate::SemanticReferenceGraph,
) {
    let truth = crate::game::test_support::recipient_truth(engine, graph);
    let mut decklists = std::collections::BTreeMap::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let mut cards = truth.libraries[&player].clone();
        cards.extend(&truth.hands[&player]);
        cards.extend(
            graph
                .battlefield
                .iter()
                .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
                .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
                .filter(|row| row.owner == player)
                .filter_map(|row| row.representation.card_definition()),
        );
        decklists.insert(player, cards);
    }
    let sampled = crate::sample_root_hypothesis(
        &engine.pack,
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
        &decklists,
        [215; 32],
    )
    .expect("sample visible hand and revealed library card");
    for revealed in graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
    {
        assert_eq!(
            sampled.libraries[&revealed.owner][revealed.depth as usize],
            revealed.definition
        );
    }
    let other = graph
        .players
        .iter()
        .map(|player| player.id)
        .find(|player| *player != graph.viewer)
        .expect("other player");
    assert_eq!(
        sampled.hands[&other],
        graph
            .visible_other_hands
            .iter()
            .filter(|card| card.owner == other)
            .map(|card| card.definition)
            .collect::<Vec<_>>()
    );
    let sampled_root = MagicEngine::from_semantic_graph(
        MatchId([216; 16]),
        [216; 32],
        engine.pack.clone(),
        graph,
        &sampled,
    )
    .expect("sampled root keeps visible cards");
    assert_eq!(
        recipient_player_view(&sampled_root, graph.viewer)
            .recipient()
            .graph(),
        graph
    );
}

#[test]
fn public_denial_by_opponent_precedes_own_second_draw_choice() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        draw_spell,
        ..
    } = setup_with_denial(true, true);
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .expect("active game")
        .players
        .get_mut(&PlayerId(1))
        .expect("denial payer")
        .life = 4_i64.into();
    stock_second_player_library(&mut engine, 970, 2);

    keep_revealed_turn_draw(&mut engine, &mut driver);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        draw_spell.expect("draw spell"),
        Target::Player(PlayerId(2)),
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve draw two".to_owned(),
    );
    let MagicOutcome::SuspendedReplacement(first) = outcome else {
        panic!("first draw denial: {outcome:?}")
    };
    assert_eq!(first.player, PlayerId(1));
    let drawing_view = recipient_player_view(&engine, PlayerId(2));
    assert_view_feature_parity(&engine, &drawing_view);
    let revealed = drawing_view
        .recipient()
        .graph()
        .revealed_draw
        .as_ref()
        .expect("publicly revealed draw");
    assert_eq!(revealed.owner, PlayerId(2));
    assert_eq!(revealed.depth, 0);
    let drawing_library = drawing_view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .expect("drawing player's library");
    assert_eq!(drawing_library.cards.len(), 1);
    assert!(
        drawing_view
            .recipient()
            .graph()
            .pending_draw_replacement
            .is_none(),
        "the nonacting recipient has no opponent decision"
    );
    let chooser_view = recipient_player_view(&engine, PlayerId(1));
    assert_view_feature_parity(&engine, &chooser_view);
    let chooser_graph = chooser_view.recipient().graph().clone();
    assert!(!chooser_graph.visible_other_hands.is_empty());
    let mut forged_depth = chooser_graph.clone();
    forged_depth.revealed_draw.as_mut().unwrap().depth = u32::MAX;
    assert_eq!(
        crate::RecipientCheckpoint::new(
            chooser_view.recipient().knowledge().clone(),
            forged_depth,
            chooser_view.recipient().rights().clone(),
        ),
        Err(crate::RecipientCheckpointError::RevealedDraw)
    );
    let mut forged_hand = chooser_graph.clone();
    forged_hand.visible_other_hands[0].handle = chooser_graph.battlefield[0].handle;
    assert_eq!(
        crate::RecipientCheckpoint::new(
            chooser_view.recipient().knowledge().clone(),
            forged_hand,
            chooser_view.recipient().rights().clone(),
        ),
        Err(crate::RecipientCheckpointError::Hand)
    );
    let chooser_root = independent_root(&engine, &chooser_graph, 213);
    assert_eq!(
        recipient_player_view(&chooser_root, PlayerId(1))
            .recipient()
            .graph(),
        &chooser_graph
    );
    assert_sampled_visible_private_rows(&engine, &chooser_view, &chooser_graph);
    let outcome = answer(&mut engine, &mut driver, &first, 1);
    let MagicOutcome::SuspendedReplacement(second) = outcome else {
        panic!("second draw choice: {outcome:?}")
    };
    assert_eq!(second.player, PlayerId(2));

    let second_view = recipient_player_view(&engine, PlayerId(2));
    assert_view_feature_parity(&engine, &second_view);
    assert_two_revealed_draws(&second_view);
    assert_two_revealed_draws(&recipient_player_view(&engine, PlayerId(1)));
    let graph = second_view.recipient().graph().clone();
    assert_sampled_visible_private_rows(&engine, &second_view, &graph);
    let pending = graph
        .pending_draw_replacement
        .as_ref()
        .expect("second draw continuation");
    assert_eq!(pending.occurrence, 1);
    assert_eq!(pending.prior.len(), 1);
    assert_eq!(pending.prior[0].occurrence, 0);
    assert!(pending.prior[0].source.is_some());
    let second_card = graph
        .revealed_draw
        .as_ref()
        .expect("second revealed card")
        .definition;
    let mut root = independent_root(&engine, &graph, 211);
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        &graph
    );
    let mut forged = graph.clone();
    forged
        .pending_draw_replacement
        .as_mut()
        .expect("second draw continuation")
        .prior[0]
        .source = None;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([212; 16]),
            [212; 32],
            engine.pack.clone(),
            &forged,
            &crate::game::test_support::recipient_truth(&engine, &forged),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let root_decision = root.pending_replacement_decision().expect("root decision");
    let root_meta = root_answer_meta(&root, PlayerId(2));
    let root_outcome = root.submit(
        root_meta,
        root_decision.choose(1).expect("skip second draw"),
    );
    let live_outcome = answer(&mut engine, &mut driver, &second, 1);
    assert!(
        matches!(live_outcome, MagicOutcome::Committed(_)),
        "live: {live_outcome:?}"
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_committed_revealed_top(&engine, viewer, second_card);
    }
    assert!(
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
            .revealed_draw
            .is_none(),
        "the temporary reveal ends with the draw request"
    );
    assert!(
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
            .prior_revealed_draws
            .is_empty()
    );
    assert!(
        matches!(root_outcome, MagicOutcome::Committed(_)),
        "root: {root_outcome:?}"
    );
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay revealed skip"),
        engine.state
    );
}

#[test]
fn earlier_reveal_survives_an_empty_current_draw_choice() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        draw_spell,
        ..
    } = setup_with_denial(true, true);
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .expect("active game")
        .players
        .get_mut(&PlayerId(1))
        .expect("denial payer")
        .life = 4_i64.into();
    stock_second_player_library(&mut engine, 995, 1);
    keep_revealed_turn_draw(&mut engine, &mut driver);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        draw_spell.expect("draw spell"),
        Target::Player(PlayerId(2)),
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve draw two with one library card".to_owned(),
    );
    let MagicOutcome::SuspendedReplacement(first) = outcome else {
        panic!("first draw denial: {outcome:?}")
    };
    let outcome = answer(&mut engine, &mut driver, &first, 1);
    let MagicOutcome::SuspendedReplacement(second) = outcome else {
        panic!("empty second draw choice: {outcome:?}")
    };
    assert_eq!(second.player, PlayerId(2));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = recipient_player_view(&engine, viewer);
        let graph = view.recipient().graph();
        assert!(graph.revealed_draw.is_none());
        assert_eq!(graph.prior_revealed_draws.len(), 1);
        assert_eq!(graph.prior_revealed_draws[0].depth, 0);
        let library = view
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .expect("drawing player's library");
        assert_eq!(library.cards.len(), 1);
    }
    let graph = recipient_player_view(&engine, PlayerId(2))
        .recipient()
        .graph()
        .clone();
    let mut root = independent_root(&engine, &graph, 219);
    let root_decision = root.pending_replacement_decision().expect("root decision");
    let root_meta = root_answer_meta(&root, PlayerId(2));
    let root_outcome = root.submit(root_meta, root_decision.choose(1).expect("skip empty draw"));
    let live_outcome = answer(&mut engine, &mut driver, &second, 1);
    assert!(
        matches!(root_outcome, MagicOutcome::Committed(_)),
        "{root_outcome:?}"
    );
    assert!(
        matches!(live_outcome, MagicOutcome::Committed(_)),
        "{live_outcome:?}"
    );
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
}

#[test]
fn revealed_two_draws_without_denial_observe_each_card() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        draw_spell,
        ..
    } = setup_with_denial(true, true);
    stock_second_player_library(&mut engine, 990, 2);
    let initial = engine.state.clone();
    keep_revealed_turn_draw(&mut engine, &mut driver);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        draw_spell.expect("draw spell"),
        Target::Player(PlayerId(2)),
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let mut outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve two revealed draws".to_owned(),
    );
    for step in 0..4 {
        outcome = match outcome {
            MagicOutcome::SuspendedReplacement(ref decision) => {
                answer(&mut engine, &mut driver, decision, 0)
            }
            complete => complete,
        };
        if step <= 1 {
            let graph = recipient_player_view(&engine, PlayerId(2));
            assert!(graph.recipient().graph().revealed_draw.is_some());
            assert_eq!(graph.recipient().graph().prior_revealed_draws.len(), step);
        }
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let drawn = engine
        .batches()
        .last()
        .expect("draw command batch")
        .events
        .iter()
        .filter(|event| {
            matches!(
                &event.kind,
                MagicEventKind::CardsDrawn {
                    player: PlayerId(2),
                    ..
                }
            )
        })
        .count();
    assert_eq!(drawn, 2);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn denied_first_draw_then_kept_second_draw_stages_in_order() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        draw_spell,
        ..
    } = setup_with_denial(true, true);
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .expect("active game")
        .players
        .get_mut(&PlayerId(1))
        .expect("denial payer")
        .life = 4_i64.into();
    stock_second_player_library(&mut engine, 980, 2);
    let initial = engine.state.clone();

    keep_revealed_turn_draw(&mut engine, &mut driver);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        draw_spell.expect("draw spell"),
        Target::Player(PlayerId(2)),
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("spell priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second spell priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve draw two".to_owned(),
    );
    let MagicOutcome::SuspendedReplacement(first) = outcome else {
        panic!("first draw denial: {outcome:?}")
    };
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))));
    let denied = *library.last().expect("first draw card");
    let kept = library[library.len() - 2];
    let outcome = answer(&mut engine, &mut driver, &first, 1);
    let MagicOutcome::SuspendedReplacement(second) = outcome else {
        panic!("second draw choice: {outcome:?}")
    };
    assert_eq!(second.player, PlayerId(2));
    let graph = recipient_player_view(&engine, PlayerId(2))
        .recipient()
        .graph()
        .clone();
    let mut root = independent_root(&engine, &graph, 218);
    let root_decision = root.pending_replacement_decision().expect("root decision");
    let root_meta = root_answer_meta(&root, PlayerId(2));
    let root_outcome = root.submit(
        root_meta,
        root_decision.choose(0).expect("keep second draw"),
    );
    let live_outcome = answer(&mut engine, &mut driver, &second, 0);
    assert!(
        matches!(live_outcome, MagicOutcome::Committed(_)),
        "{live_outcome:?}"
    );
    assert!(
        matches!(root_outcome, MagicOutcome::Committed(_)),
        "{root_outcome:?}"
    );
    let events = &engine.batches().last().expect("draw command batch").events;
    let denied_index = events
        .iter()
        .position(|event| {
            matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
                if batch.transitions.iter().any(|transition| transition.old_object == denied))
        })
        .expect("denied card moves");
    let kept_index = events
        .iter()
        .position(|event| {
            matches!(&event.kind, MagicEventKind::CardsDrawn { cards, .. }
                if cards.transitions.iter().any(|transition| transition.old_object == kept))
        })
        .expect("later card is drawn");
    assert!(denied_index < kept_index);
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn restriction_expires_at_the_beginning_of_the_players_next_actual_turn() {
    let SanctuarySetup {
        mut engine,
        mut driver,
        vanilla,
        ..
    } = setup(false);
    let decision = begin_draw(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    assert!(!engine.can_attack_defender(vanilla, PlayerId(1), PlayerId(2)));
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert!(engine.state.effects().is_empty());
}
