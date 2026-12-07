//! Chooser-visible variable decisions built from recipient graph facts.
use super::*;

const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
const ICE_CAULDRON: &str = "2b7e4e70-53b1-4d4f-bdcc-56c2e15f367a";
const MANA_BATTERY: &str = "00000000-0000-4000-8000-000000000335";
const MANA_BATTERY_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000335","name":"Variable Mana Battery","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters with two charge counters on it.\n{T}, Remove any number of charge counters from this artifact: Add {B}, then add an additional {B} for each charge counter removed this way.","keywords":[],"produced_mana":null}"#;

#[test]
fn variable_mana_ability_keeps_its_activation_in_the_recipient_root() {
    let pack = CardPack::from_json_lines(MANA_BATTERY_CARD).expect("battery pack");
    let definition = pack.id_for_oracle(MANA_BATTERY).expect("battery");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([173; 16]),
        [173; 32],
        pack.clone(),
        [(viewer, vec![definition]), (PlayerId(2), vec![definition])],
        1,
    )
    .expect("game");
    let meta = |game: &MagicEngine, player: PlayerId, command| MagicCommandMeta {
        match_id: game.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: game.state.revision,
        origin: CommandOrigin::Player,
    };
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)))[0];
    let outcome = engine.submit(
        meta(&engine, viewer, 1),
        MagicCommand::CastSpell { object: card },
    );
    assert!(matches!(
        crate::game::test_support::paid(&mut engine, outcome),
        MagicOutcome::Committed(_)
    ));
    for (player, command) in [(viewer, 2), (PlayerId(2), 3)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, command), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let ability_ordinal = engine
        .effective_activated_abilities(source)
        .expect("battery abilities")[0]
        .0;
    let outcome = engine.submit(
        meta(&engine, viewer, 4),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source,
                ability_ordinal,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("variable graph");
    assert_eq!(projected_view(&engine, viewer).recipient().graph(), &graph);
    assert!(
        graph
            .pending_variables
            .as_ref()
            .unwrap()
            .mana_ability
            .is_some()
    );
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([174; 16]),
        [174; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent battery root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
}

#[test]
fn pending_activation_variables_build_an_independent_recipient_root() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .expect("pack");
    let cauldron = pack.id_for_oracle(ICE_CAULDRON).expect("Ice Cauldron");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([77; 16]),
        [77; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![crate::PuzzleCard {
                definition: cauldron,
                owner: viewer,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .expect("engine");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(cauldron))
        .expect("source");
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: viewer,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let variables = graph.pending_variables.as_ref().expect("variables");
    let crate::SemanticPendingSubject::ActivatedAbility {
        source: handle,
        ability_ordinal: 0,
    } = variables.subject
    else {
        panic!("activated variable subject")
    };
    assert!(graph.battlefield.iter().any(|row| row.handle == handle));
    assert_eq!(variables.variables.len(), 1);
    assert_changed_decision_rejected(
        &pack,
        &projected_view(&engine, viewer),
        "decision.variable.options",
        |view| {
            view.variable
                .as_mut()
                .expect("variable choice")
                .variables
                .clear();
        },
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_variables.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([78; 16]),
        [78; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 77, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 78, bindings);
    assert_eq!(
        rebuilt.pending_answers(8).expect("root answers"),
        original.pending_answers(8).expect("original answers")
    );
    let answer = original
        .pending_answers(8)
        .expect("X answers")
        .choices
        .into_iter()
        .next()
        .expect("X answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original X answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root X answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

#[test]
fn pending_cast_variables_build_an_independent_recipient_root() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let fireball = pack.id_for_oracle(FIREBALL).expect("fireball");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([57; 16]),
        [57; 32],
        pack.clone(),
        [
            (viewer, vec![mountain, fireball, fireball]),
            (PlayerId(2), vec![mountain, fireball, fireball]),
        ],
        3,
    )
    .expect("engine");
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)));
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .expect("land");
    let spell = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(fireball))
        .expect("spell");
    let meta = |engine: &MagicEngine, id| MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(1),
        player: viewer,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let outcome = engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let variables = graph.pending_variables.as_ref().expect("variables");
    assert!(matches!(
        variables.subject,
        crate::SemanticPendingSubject::Cast(_)
    ));
    assert_eq!(variables.variables.len(), 1);
    assert!(
        graph
            .recipient_hand
            .iter()
            .any(|card| variables.subject == crate::SemanticPendingSubject::Cast(card.handle))
    );
    let view = projected_view(&engine, viewer);
    let view_variables = view
        .recipient()
        .graph()
        .pending_variables
        .as_ref()
        .expect("view variables");
    assert!(view.recipient().graph().recipient_hand.iter().any(|card| {
        view_variables.subject == crate::SemanticPendingSubject::Cast(card.handle)
    }));
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_variables.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([58; 16]),
        [58; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 57, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 58, bindings);
    let answers = rebuilt.pending_answers(8).expect("rebuilt answers");
    assert_eq!(
        answers,
        original.pending_answers(8).expect("original answers")
    );
    let answer = answers.choices.first().expect("X choice");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(answer, 1024)
        .expect("original answer")
    else {
        panic!("original X answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(answer, 1024)
        .expect("rebuilt answer")
    else {
        panic!("rebuilt X answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("rebuilt result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}
