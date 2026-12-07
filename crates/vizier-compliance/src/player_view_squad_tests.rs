//! Native/recipient execution for each squad cost and the canonical exemplars.
pub(crate) fn mana_foundation_and_exemplar_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/squad-mana-paid", 0),
        ("foundation/02-casting/squad-colored-paid", 0),
        ("foundation/02-casting/squad-unpaid", 0),
        ("foundation/02-casting/squad-insufficient-mana", 1),
        ("foundation/02-casting/squad-uncast-entry", 0),
        ("foundation/02-casting/squad-source-left", 0),
        ("sets/40K/ultramarines-honour-guard", 0),
    ]);
}

#[test]
fn hypothetical_squad_keeps_two_exact_cost_elections() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "two differently priced Squad instances preserve their independent elections",
        include_bytes!("testdata/squad-independent-instances-original.mtg"),
        include_str!("testdata/squad-independent-instances-original.check"),
    )]);
}
pub(crate) fn exile_foundation_and_exemplar_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/squad-exile-paid", 0),
        ("foundation/02-casting/squad-exile-unpaid", 0),
        ("foundation/02-casting/squad-exile-wrong-owner", 1),
        ("sets/PIP/ruthless-radrat", 0),
    ]);
    let source = include_str!("../../../compliance/cases/sets/PIP/ruthless-radrat.mtg").replace(
        "$blocker -> $ready, $second -> $ready",
        "$blocker -> $ready",
    );
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source.as_bytes(), "squad-menace-single-blocker.mtg", path);
        assert_eq!(
            result.code,
            1,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

fn send(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) -> MagicOutcome {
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
    engine.submit(meta, command)
}
fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let result = send(engine, player, command);
    assert!(
        !matches!(result, MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)),
        "{result:?}"
    );
}
fn advance(engine: &mut MagicEngine) {
    if let Some(payment) = engine.pending_payment() {
        let graph = engine.semantic_reference_graph(payment.player).unwrap();
        let counts = &graph
            .pending_payment
            .as_ref()
            .unwrap()
            .announcement
            .choices
            .as_ref()
            .unwrap()
            .replicate_payments;
        let election = payment
            .replicate_available
            .iter()
            .find(|id| counts.get(id).copied().unwrap_or(0) < 2)
            .copied();
        let choice = election.map_or_else(
            || ManaPaymentChoice::AutoPay {
                sacrifices: payment.sacrifices.clone(),
            },
            |ability| ManaPaymentChoice::Replicate { ability },
        );
        submit(
            engine,
            payment.player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice,
            },
        );
        if election.is_some() {
            let mut stale = crate::player_view_sequence_tests::checkpoint(engine);
            let before = stale.state().canonical_hash();
            let result = send(
                &mut stale,
                payment.player,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(
                matches!(result, MagicOutcome::Rejected(_)),
                "stale election {result:?}"
            );
            assert_eq!(stale.state().canonical_hash(), before);
        }
    } else if let Some(order) = engine.pending_trigger_order_decision() {
        submit(
            engine,
            order.player,
            order.choose(order.candidates.clone()).unwrap(),
        );
    } else {
        crate::player_view_sequence_tests::pass(engine);
    }
}

fn root_sequence(source: &str) {
    let mut fixture = crate::player_view_sequence_tests::ready(source);
    let payer = fixture.players["A"];
    submit(
        &mut fixture.engine,
        payer,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    for boundary in 0..20 {
        let pending = fixture.engine.pending_payment().is_some()
            || fixture.engine.pending_trigger_order_decision().is_some();
        let complete = !pending
            && fixture
                .engine
                .semantic_reference_graph(payer)
                .unwrap()
                .stack
                .is_empty();
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if pending && viewer != payer {
                assert!(
                    matches!(
                        rebuilt,
                        Err(vizier_magic::SimulationError::IncompleteKnowledge)
                    ),
                    "foreign decision at {boundary}"
                );
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("squad boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if !complete {
                let mut native = crate::player_view_sequence_tests::checkpoint(&fixture.engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if complete {
            break;
        }
        advance(&mut fixture.engine);
    }
    let graph = fixture.engine.semantic_reference_graph(payer).unwrap();
    assert_eq!(graph.battlefield.len(), 3);
    assert!(graph.stack.is_empty());
    assert!(fixture.engine.pending_payment().is_none());
}
pub(crate) fn mana_elections_and_entry_copies_survive_independent_roots() {
    root_sequence(include_str!(
        "../../../compliance/cases/foundation/02-casting/squad-mana-paid.mtg"
    ));
}
pub(crate) fn exile_elections_and_committed_costs_survive_independent_roots() {
    // Distinct material definitions make each public graveyard-to-exile
    // successor identifiable without assuming links between identical cards.
    root_sequence(include_str!("testdata/squad-exile-unique-successors.mtg"));
}
