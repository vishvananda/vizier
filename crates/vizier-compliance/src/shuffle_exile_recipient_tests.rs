//! Retained hypothetical fixtures and printed Whirlpool recipient continuations.
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    AbilityActivation, MagicCommand, MagicEngine, ManaPaymentChoice, SemanticLocation,
    SemanticRegionHandle, SemanticRootHypothesis, SimulationError, ViewerProjection,
};

#[test]
fn original_hand_shuffle_and_timed_exile_stay_paired() {
    let template = include_str!("testdata/timed-exile-end-of-turn-original.mtg");
    let source = vizier_compliance_core::template::expand_input(template, None).unwrap();
    let check = vizier_compliance_core::template::expand_check(
        include_str!("testdata/timed-exile-end-of-turn-original.check"),
        template,
        None,
    )
    .unwrap();
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "original activated shuffle",
            include_bytes!("testdata/activated-hand-shuffle-receipt-replacement-original.mtg"),
            include_str!("testdata/activated-hand-shuffle-receipt-replacement-original.check"),
        ),
        ("original timed exile template", source.as_bytes(), &check),
    ]);
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> Result<MagicEngine, SimulationError> {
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
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        ..engine
            .recipient_audit_successors(&projection, &decoded)
            .unwrap()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                hand
            },
        );
    }
    MagicEngine::from_semantic_graph(
        MatchId([201; 16]),
        [202; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    )
}

#[test]
fn printed_whirlpool_lamp_choice_resumes_from_owner_and_opponent_roots() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/activated-hand-shuffle-receipt-replacement.mtg"
    );
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Whirlpool Warrior",
        "Aladdin's Lamp",
        "Island",
        "Mountain",
        "Plains",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "Whirlpool recipient root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1); // Pay for the Lamp's draw replacement.
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let payer = executed.fixture.players["A"];
    let opponent = executed.fixture.players["B"];
    let source = executed.fixture.objects["source"];
    let mut engine = executed.fixture.engine;
    crate::player_view_sequence_tests::submit(
        &mut engine,
        payer,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    if let Some(payment) = engine.pending_payment() {
        crate::player_view_sequence_tests::submit(
            &mut engine,
            payer,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
    }
    for _ in 0..8 {
        if engine.pending_object_group_decision().is_some() {
            break;
        }
        crate::player_view_sequence_tests::pass(&mut engine);
    }
    let decision = engine
        .pending_object_group_decision()
        .expect("Lamp's hidden selection");
    assert_eq!(decision.authority, payer);
    assert_eq!(decision.candidates.len(), 2);
    assert_eq!(
        engine.hidden_zone_cards(payer).1.len(),
        0,
        "hands shuffled before draw"
    );
    let mut rebuilt = root(&engine, payer).expect("owner reconstructs current Lamp choice");
    assert!(
        matches!(
            root(&engine, opponent),
            Err(SimulationError::IncompleteKnowledge)
        ),
        "opponent must not acquire private choice"
    );
    for player in engine.players() {
        assert_eq!(
            engine.semantic_reference_graph(player).unwrap(),
            rebuilt.semantic_reference_graph(player).unwrap()
        );
    }
    let root_choice = rebuilt.pending_object_group_decision().unwrap();
    assert_eq!(root_choice.candidates.len(), 2);
    // Candidate order is part of the owner's issued choice; test each legal
    // alternative from a fresh root, without exposing either to the opponent.
    for index in 0..2 {
        let mut branch = root(&engine, payer).unwrap();
        let pending = branch.pending_object_group_decision().unwrap();
        let command = pending.choose(vec![pending.candidates[index]]).unwrap();
        crate::player_view_sequence_tests::submit(&mut branch, payer, command);
        assert_eq!(branch.hidden_zone_cards(payer).1.len(), 2);
        assert_eq!(branch.hidden_zone_cards(opponent).1.len(), 1);
    }
    let native_choice = decision.choose(vec![decision.candidates[0]]).unwrap();
    let rebuilt_choice = root_choice.choose(vec![root_choice.candidates[0]]).unwrap();
    crate::player_view_sequence_tests::submit(&mut engine, payer, native_choice);
    crate::player_view_sequence_tests::submit(&mut rebuilt, payer, rebuilt_choice);
    for player in engine.players() {
        assert_eq!(
            engine.semantic_reference_graph(player).unwrap(),
            rebuilt.semantic_reference_graph(player).unwrap()
        );
    }
    assert_eq!(engine.hidden_zone_cards(payer).1.len(), 2);
    assert_eq!(engine.hidden_zone_cards(opponent).1.len(), 1);
}

fn object_in_zone(
    engine: &MagicEngine,
    oracle: &str,
    zone: vizier_magic::state::ZoneKind,
    owner: Option<PlayerId>,
) -> vizier_core::ObjectId {
    let id = engine
        .card_pack()
        .id_for_oracle(oracle)
        .expect("printed definition");
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, owner).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            engine
                .state()
                .active_object(*object)
                .and_then(|row| row.representation.card_like())
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(id)
        })
        .expect("card in expected zone")
}

#[test]
fn printed_rob_checkpoint_keeps_linked_land_and_spell_permission_in_both_roots() {
    use vizier_magic::Target;
    use vizier_magic::state::ZoneKind;
    const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
    const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
    let template =
        include_str!("../../../compliance/cases/foundation/05-effects/timed-exile-end-of-turn.mtg");
    let source = vizier_compliance_core::template::expand_input(template, None).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Rob the Archives",
        "Lightning Bolt",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(&source, "Rob recipient root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(2); // Resolve Rob and restore the fixture checkpoint.
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let payer = executed.fixture.players["A"];
    let opponent = executed.fixture.players["B"];
    let native = executed.fixture.engine;
    for viewer in [payer, opponent] {
        let mut rebuilt = root(&native, viewer).expect("linked exile permission root");
        for recipient in [payer, opponent] {
            assert_eq!(
                native.semantic_reference_graph(recipient).unwrap(),
                rebuilt.semantic_reference_graph(recipient).unwrap()
            );
        }
        let mut baseline = native.clone();
        for engine in [&mut baseline, &mut rebuilt] {
            let land = object_in_zone(engine, MOUNTAIN, ZoneKind::Exile, None);
            crate::player_view_sequence_tests::submit(
                engine,
                payer,
                MagicCommand::PlayLand { object: land },
            );
            object_in_zone(engine, MOUNTAIN, ZoneKind::Battlefield, None);
            let bolt = object_in_zone(engine, BOLT, ZoneKind::Exile, None);
            crate::player_view_sequence_tests::submit(
                engine,
                payer,
                MagicCommand::CastSpell { object: bolt },
            );
            let pending = engine.pending_target_decision().expect("Bolt target");
            let command = pending.choose_single(Target::Player(opponent)).unwrap();
            crate::player_view_sequence_tests::submit(engine, payer, command);
            if let Some(payment) = engine.pending_payment() {
                crate::player_view_sequence_tests::submit(
                    engine,
                    payer,
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::auto_pay(),
                    },
                );
            }
            crate::player_view_sequence_tests::pass(engine);
            crate::player_view_sequence_tests::pass(engine);
            object_in_zone(engine, BOLT, ZoneKind::Graveyard, Some(payer));
            let view = engine.semantic_reference_graph(payer).unwrap();
            assert_eq!(
                view.players
                    .iter()
                    .find(|player| player.id == opponent)
                    .unwrap()
                    .life
                    .get(),
                17
            );
        }
        for recipient in [payer, opponent] {
            assert_eq!(
                baseline.semantic_reference_graph(recipient).unwrap(),
                rebuilt.semantic_reference_graph(recipient).unwrap()
            );
        }
    }
}
