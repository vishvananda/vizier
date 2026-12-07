//! Reconstruct current conditional casting continuations from serialized recipient facts.
use crate::player_view_sequence_tests::{checkpoint, pass, ready, truth};
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::state::{GameInt, ModeId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    Target, TargetSelection, VariableSelection,
};

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or_else(|| ClientCommandId(engine.state().revision().0 + 500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedPayment(_)
        ),
        "{outcome:?}"
    );
}

fn rebuild(
    engine: &MagicEngine,
    graph: &vizier_magic::SemanticReferenceGraph,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    let decoded = vizier_magic_wire::decode_reference_graph(
        &vizier_magic_wire::encode_reference_graph(graph).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(&decoded, graph);
    let mut hypothesis = truth(engine, graph);
    // This test's two draws remain in the foreign hand in draw order. This is
    // an explicit hidden-card hypothesis, never a public successor inference.
    for fact in &graph.rules_history {
        if let vizier_magic::state::HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = fact.kind
        {
            hypothesis
                .drawn_hand_slots
                .entry(player)
                .or_default()
                .insert(ordinal, ordinal - 1);
        }
    }
    MagicEngine::from_semantic_graph(
        vizier_core::MatchId([247; 16]),
        [247; 32],
        engine.card_pack().clone(),
        &decoded,
        &hypothesis,
    )
}

fn advance(engine: &mut MagicEngine) {
    if let Some(pending) = engine.pending_mode_decision() {
        assert_eq!((pending.minimum, pending.maximum), (1, 2));
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes: vec![ModeId(1), ModeId(2)],
            },
        );
    } else if let Some(pending) = engine.pending_variable_decision() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseVariables {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                variables: vec![VariableSelection {
                    variable: pending.variables[0].id,
                    value: GameInt::new(2),
                }],
            },
        );
    } else if let Some(pending) = engine.pending_target_decision() {
        let groups = pending
            .groups
            .iter()
            .enumerate()
            .map(|(index, group)| TargetSelection {
                group_id: group.id,
                targets: vec![Target::Player(if index == 0 {
                    PlayerId(1)
                } else {
                    PlayerId(2)
                })],
                divisions: Vec::new(),
            })
            .collect();
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseTargets {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                groups,
            },
        );
    } else if let Some(pending) = engine.pending_payment() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
    } else {
        pass(engine);
    }
}

#[test]
fn commander_component_and_modal_continuations_rebuild_for_recipients() {
    let mut fixture = ready(include_str!(
        "../../../compliance/cases/foundation/05-effects/commander-modes-both.mtg"
    ));
    let payer = fixture.players["A"];
    let mut saw_modes = false;
    let mut saw_variables = false;
    let mut saw_targets = false;
    let mut saw_payment = false;
    for boundary in 0..8 {
        saw_modes |= fixture.engine.pending_mode_decision().is_some();
        saw_variables |= fixture.engine.pending_variable_decision().is_some();
        saw_targets |= fixture.engine.pending_target_decision().is_some();
        saw_payment |= fixture.engine.pending_payment().is_some();
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let root = rebuild(&fixture.engine, &graph);
            if viewer != payer && (1..=4).contains(&boundary) {
                assert!(
                    matches!(
                        root,
                        Err(vizier_magic::SimulationError::IncompleteKnowledge)
                    ),
                    "boundary {boundary}: {:?}",
                    root.err()
                );
                continue;
            }
            let mut root = root
                .unwrap_or_else(|error| panic!("boundary {boundary} viewer {viewer:?}: {error:?}"));
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary > 0 && boundary < 7 {
                let mut native = checkpoint(&fixture.engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap(),
                        "boundary {boundary} viewer {viewer:?}"
                    );
                }
            }
        }
        if boundary == 0 {
            submit(
                &mut fixture.engine,
                payer,
                MagicCommand::CastSpell {
                    object: fixture.objects["subject"],
                },
            );
        } else if boundary < 7 {
            advance(&mut fixture.engine);
        }
    }
    assert!(saw_modes && saw_variables && saw_targets && saw_payment);
}
