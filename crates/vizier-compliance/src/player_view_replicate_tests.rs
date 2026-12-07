//! Both recipients wire-round-trip and bind replicate's casting and copy decisions.
pub(crate) fn replicate_foundation_and_exemplars_agree_through_player_view() {
    crate::player_view_replicate_energy_tests::energy_foundations_and_exemplar_agree_through_both_views();
    crate::player_view_replicate_energy_tests::exemplar_agrees_with_oracle_through_both_views();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/replicate-paid-draw", 0),
        ("foundation/02-casting/replicate-unaffordable", 1),
        ("foundation/02-casting/replicate-wrong-color", 1),
        ("foundation/02-casting/replicate-zero-and-near-miss", 0),
        ("foundation/02-casting/replicate-new-target", 0),
        ("foundation/02-casting/replicate-countered-original", 0),
        ("sets/GPT/train-of-thought", 0),
        ("sets/GPT/shattering-spree", 0),
        ("sets/GPT/pyromatics", 0),
        ("sets/GPT/vacuumelt", 0),
    ]);
}

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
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
    let result = engine.submit(meta, command);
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
            .enumerate()
            .find(|(index, id)| {
                counts.get(id).copied().unwrap_or(0) < if *index == 0 { 1 } else { 2 }
            })
            .map(|(_, id)| *id);
        submit(
            engine,
            payment.player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: election.map_or_else(ManaPaymentChoice::auto_pay, |ability| {
                    ManaPaymentChoice::Replicate { ability }
                }),
            },
        );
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

pub(crate) fn instance_elections_and_copies_survive_independent_recipient_roots() {
    crate::player_view_replicate_energy_tests::energy_elections_payment_and_copies_survive_independent_recipient_roots();
    assert_instance_elections_and_copies(
        include_str!("testdata/replicate-independent-instances-original.mtg"),
        32,
    );
}

pub(crate) fn assert_instance_elections_and_copies(source: &str, expected_life: i64) {
    let mut fixture = crate::player_view_sequence_tests::ready(source);
    let payer = fixture.players["A"];
    submit(
        &mut fixture.engine,
        payer,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    for boundary in 0..24 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if (fixture.engine.pending_payment().is_some()
                || fixture.engine.pending_trigger_order_decision().is_some())
                && viewer != payer
            {
                assert!(
                    matches!(
                        rebuilt,
                        Err(vizier_magic::SimulationError::IncompleteKnowledge)
                    ),
                    "foreign private decision boundary {boundary}"
                );
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("replicate boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if !fixture
                .engine
                .semantic_reference_graph(payer)
                .unwrap()
                .stack
                .is_empty()
                || fixture.engine.pending_payment().is_some()
                || fixture.engine.pending_trigger_order_decision().is_some()
            {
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
        if fixture
            .engine
            .semantic_reference_graph(payer)
            .unwrap()
            .stack
            .is_empty()
            && fixture.engine.pending_payment().is_none()
            && fixture.engine.pending_trigger_order_decision().is_none()
        {
            break;
        }
        advance(&mut fixture.engine);
    }
    assert_eq!(
        fixture
            .engine
            .semantic_reference_graph(payer)
            .unwrap()
            .players
            .iter()
            .find(|player| player.id == payer)
            .unwrap()
            .life
            .get(),
        expected_life
    );
}
