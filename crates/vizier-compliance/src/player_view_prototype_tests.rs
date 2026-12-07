//! Prototype uses the ordinary issued alternate-form action and payment continuation.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PaymentSelection, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis,
    ViewerProjection,
};

#[test]
fn foundation_and_exemplars_agree_through_player_view() {
    crate::prototype_card_packet_tests::assert_card_contracts();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/prototype-affinity", 0),
        ("foundation/02-casting/prototype-colored", 0),
        ("foundation/02-casting/prototype-double-colored", 0),
        ("foundation/02-casting/prototype-normal", 0),
        ("foundation/02-casting/prototype-retains-ability", 0),
        ("foundation/02-casting/prototype-return-resets", 0),
        ("foundation/02-casting/prototype-stack", 0),
        ("foundation/02-casting/prototype-without-inset", 1),
        ("foundation/02-casting/prototype-wrong-color", 1),
        ("sets/BRO/blitz-automaton", 0),
        ("sets/BRO/goring-warplow", 0),
        ("sets/BRO/rust-goliath", 0),
        ("sets/MH3/frogmyr-enforcer", 0),
    ]);
}

fn ready() -> crate::BuiltFixture {
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/prototype-colored.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Blitz Automaton",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "prototype root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    input.actions.clear();
    crate::execute_fixture(fixture, &input).unwrap().fixture
}

fn submit(engine: &mut MagicEngine, command: MagicCommand) -> MagicOutcome {
    let player = PlayerId(1);
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine
                .pending_command_id()
                .unwrap_or(ClientCommandId(engine.state().revision().0 + 700)),
            actor: ActorId(1),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    );
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
        ),
        "{outcome:?}"
    );
    outcome
}

fn assert_roots_and_wire(engine: &MagicEngine) {
    for viewer in engine.players() {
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
        let view = engine
            .player_view(
                &mut ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                },
            )
            .unwrap();
        assert_eq!(
            vizier_magic_wire::decode_player_view(
                &vizier_magic_wire::encode_player_view(&view).unwrap(),
                engine.card_pack()
            )
            .unwrap(),
            view
        );
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        assert_eq!(decoded, graph);
        let mut hypothesis = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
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
        let rebuilt = MagicEngine::from_semantic_graph(
            MatchId([180; 16]),
            [180; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        );
        // The other recipient cannot reconstruct the caster's still-private
        // announcement. Supplying a guessed hand must not grant its payment cursor.
        if engine.pending_payment().is_some() && viewer != PlayerId(1) {
            assert!(matches!(
                rebuilt,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
            continue;
        }
        let rebuilt = rebuilt.unwrap();
        for recipient in engine.players() {
            assert_eq!(
                rebuilt.semantic_reference_graph(recipient).unwrap(),
                engine.semantic_reference_graph(recipient).unwrap()
            );
        }
    }
}

#[test]
fn cast_payment_stack_and_resolution_rebuild_for_both_recipients() {
    let fixture = ready();
    let object = fixture.objects["subject"];
    let mut engine = fixture.engine;
    assert_roots_and_wire(&engine);
    let outcome = submit(&mut engine, MagicCommand::PlayBackFace { object });
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    assert_roots_and_wire(&engine);
    let checkpoint = engine.serialization_record();
    let restored =
        MagicEngine::from_serialization_record(engine.card_pack().clone(), checkpoint.clone())
            .unwrap();
    assert_eq!(restored.serialization_record(), checkpoint);
    submit(
        &mut engine,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0, 0, 1],
                ..Default::default()
            }),
        },
    );
    assert_roots_and_wire(&engine);
    for _ in 0..2 {
        crate::player_view_sequence_tests::pass(&mut engine);
    }
    assert_roots_and_wire(&engine);
    let permanent = engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            matches!(object.role, vizier_magic::state::ObjectRole::Permanent(_)).then_some(id)
        })
        .unwrap();
    let copiable = vizier_magic::state::derive_copiable_values(
        engine.state(),
        engine.card_pack().catalog(),
        &vizier_magic::state::CharacteristicRules::default(),
        permanent,
    )
    .unwrap();
    assert_eq!(copiable.power.unwrap().get(), 3);
    assert_eq!(copiable.toughness.unwrap().get(), 2);
}
