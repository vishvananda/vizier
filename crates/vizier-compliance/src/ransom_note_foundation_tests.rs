//! Preserve the hypothetical life-gain mode alongside printed modal witnesses.
#[test]
fn original_modal_draw_and_life_gain_remain_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original activated draw and life gain modes",
        include_bytes!("testdata/modal-draw-activated-original.mtg"),
        include_str!("testdata/modal-draw-activated-original.check"),
    )]);
}

#[test]
fn printed_ransom_note_mode_and_payment_rebuild_for_both_recipients() {
    use vizier_core::{ActorId, ClientCommandId, PlayerId};
    use vizier_magic::state::ModeId;
    use vizier_magic::{
        AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
        MagicOutcome, ManaPaymentChoice, SimulationError,
    };

    fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: engine
                    .pending_command_id()
                    .unwrap_or_else(|| ClientCommandId(engine.state().revision().0 + 500)),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            command,
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedModes(_)
                    | MagicOutcome::SuspendedPayment(_)
            ),
            "{outcome:?}"
        );
    }
    fn advance(engine: &mut MagicEngine) {
        if let Some(mode) = engine.pending_mode_decision() {
            submit(
                engine,
                mode.player,
                MagicCommand::ChooseModes {
                    decision_id: mode.id,
                    decision_revision: mode.expected_revision,
                    modes: vec![ModeId(3)],
                },
            );
        } else if let Some(payment) = engine.pending_payment() {
            submit(
                engine,
                payment.player,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
        } else {
            crate::player_view_sequence_tests::pass(engine);
        }
    }
    let source =
        include_str!("../../../compliance/cases/foundation/05-effects/modal-draw-activated.mtg");
    let oracle = serde_json::from_str(
        include_str!("../../../fixtures/cards/ransom-note-exemplar.jsonl").trim(),
    )
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &["Ransom Note", "Urza's Bauble", "Grizzly Bears"],
        &[oracle],
    )
    .unwrap();
    let parsed = crate::parse_input(source, "printed Ransom Note root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let payer = fixture.players["A"];
    let owner = fixture.players["B"];
    let note = fixture.objects["draw_note"];
    let mut engine = fixture.engine;
    submit(
        &mut engine,
        payer,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: note,
                ability_ordinal: 1,
            },
        },
    );
    for boundary in 0..5 {
        for viewer in engine.players() {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let result = crate::player_view_sequence_tests::rebuild(&engine, &graph);
            if viewer != payer
                && (engine.pending_mode_decision().is_some() || engine.pending_payment().is_some())
                && matches!(&result, Err(SimulationError::IncompleteKnowledge))
            {
                continue;
            }
            let mut root = result.unwrap_or_else(|error| {
                panic!("Ransom Note boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in engine.players() {
                assert_eq!(
                    engine.semantic_reference_graph(recipient).unwrap(),
                    root.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary < 4 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary < 4 {
            advance(&mut engine);
        }
    }
    assert_eq!(
        engine.hidden_zone_cards(payer).1.len(),
        1,
        "the controller draws the chosen mode once"
    );
    let flow = engine.state().active_flow_context().unwrap();
    let graveyard = flow
        .objects_in(
            flow.location(vizier_magic::state::ZoneKind::Graveyard, Some(owner))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        graveyard.len(),
        1,
        "opponent-owned Note was sacrificed to its owner's graveyard"
    );
}
