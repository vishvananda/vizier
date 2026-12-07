//! Conspire uses the same issued casting/payment/copy handles for both recipients.
pub(crate) fn foundation_and_exemplars_agree_through_both_views() {
    crate::player_view_conspire_grant_tests::grants_and_exemplar_agree_through_both_views();
    crate::player_view_conspire_grant_tests::independent_grants_and_retargeting_agree_through_both_views();
    crate::player_view_conspire_grant_tests::grant_domains_and_refusals_agree_through_both_views();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/conspire-paid", 0),
        ("foundation/02-casting/conspire-payers-left", 0),
        ("foundation/02-casting/conspire-near-miss", 0),
        ("foundation/02-casting/conspire-declined", 0),
        ("foundation/02-casting/conspire-hybrid", 0),
        ("foundation/02-casting/conspire-new-target", 0),
        ("foundation/02-casting/conspire-countered-original", 0),
        ("foundation/02-casting/conspire-wrong-color", 1),
        ("foundation/02-casting/conspire-colorless", 1),
        ("foundation/02-casting/conspire-noncreature", 1),
        ("foundation/02-casting/conspire-opponent", 1),
        ("foundation/02-casting/conspire-tapped", 1),
        ("foundation/02-casting/conspire-duplicate", 1),
        ("foundation/02-casting/conspire-only-one", 1),
        ("sets/SHM/memory-sluice", 0),
        ("sets/SHM/gleeful-sabotage", 0),
        ("sets/SHM/burn-trail", 0),
        ("sets/SHM/barkshell-blessing", 0),
    ]);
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
        let election = payment.replicate_available.first().copied();
        submit(
            engine,
            payment.player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: election.map_or_else(
                    || ManaPaymentChoice::AutoPay {
                        sacrifices: payment.sacrifices.clone(),
                    },
                    |ability| ManaPaymentChoice::Replicate { ability },
                ),
            },
        );
        if let Some(ability) = election {
            let current = engine.pending_payment().unwrap();
            assert!(
                !current.replicate_available.contains(&ability),
                "an instance can be elected only once"
            );
            for (id, revision) in [
                (payment.id, payment.expected_revision),
                (current.id, current.expected_revision),
            ] {
                let mut refused = crate::player_view_sequence_tests::checkpoint(engine);
                let before = refused.serialization_record();
                let meta = MagicCommandMeta {
                    match_id: refused.match_id(),
                    command_id: ClientCommandId(90_000 + revision.0),
                    actor: ActorId(u64::from(payment.player.0)),
                    player: payment.player,
                    base_revision: refused.state().revision(),
                    origin: CommandOrigin::Player,
                };
                let outcome = refused.submit(
                    meta,
                    MagicCommand::ChoosePayment {
                        decision_id: id,
                        decision_revision: revision,
                        choice: ManaPaymentChoice::Replicate { ability },
                    },
                );
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(_)),
                    "stale or duplicate election: {outcome:?}"
                );
                assert_eq!(refused.serialization_record(), before);
            }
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

pub(crate) fn payment_and_copy_boundaries_rebuild_from_both_recipient_roots() {
    crate::player_view_conspire_grant_tests::elected_grants_rebuild_and_execute_from_both_recipient_roots();
    for source in [
        // The printed targeted witnesses also ask to retarget their copies;
        // retain the original untargeted independent-root sequence here.
        include_str!("testdata/conspire-root-paid-original.mtg"),
        include_str!("testdata/conspire-root-payer-left-original.mtg"),
    ] {
        root_sequence(source);
    }
}

fn root_sequence(source: &str) {
    let mut fixture = crate::player_view_sequence_tests::ready(source);
    let payer = fixture.players["A"];
    verify_roots(&fixture.engine, payer);
    submit(
        &mut fixture.engine,
        payer,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    while fixture.engine.pending_payment().is_some() {
        verify_roots(&fixture.engine, payer);
        advance(&mut fixture.engine);
    }
    if let Some(object) = fixture.objects.get("counter").copied() {
        verify_roots(&fixture.engine, payer);
        let outcome = send(
            &mut fixture.engine,
            payer,
            MagicCommand::CastSpell { object },
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("{outcome:?}")
        };
        submit(
            &mut fixture.engine,
            payer,
            targets
                .choose_single(vizier_magic::Target::Object(fixture.objects["one"]))
                .unwrap(),
        );
    }
    for _ in 0..16 {
        verify_roots(&fixture.engine, payer);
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
    let graph = fixture.engine.semantic_reference_graph(payer).unwrap();
    assert!(graph.stack.is_empty());
    assert_eq!(
        graph
            .players
            .iter()
            .find(|p| p.id == payer)
            .unwrap()
            .life
            .get(),
        26
    );
    assert_eq!(
        graph
            .players
            .iter()
            .find(|p| p.id == payer)
            .unwrap()
            .turn_usage
            .spells_cast
            .get(),
        if fixture.objects.contains_key("counter") {
            2
        } else {
            1
        }
    );
}

fn verify_roots(engine: &MagicEngine, payer: PlayerId) {
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let rebuilt = crate::player_view_sequence_tests::rebuild(engine, &graph);
        if (engine.pending_payment().is_some() || engine.pending_trigger_order_decision().is_some())
            && viewer != payer
        {
            assert!(matches!(
                rebuilt,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
            continue;
        }
        let mut root =
            rebuilt.unwrap_or_else(|error| panic!("conspire recipient {viewer:?}: {error:?}"));
        for recipient in engine.players() {
            assert_eq!(
                root.semantic_reference_graph(recipient).unwrap(),
                engine.semantic_reference_graph(recipient).unwrap()
            );
        }
        if !engine
            .semantic_reference_graph(payer)
            .unwrap()
            .stack
            .is_empty()
            || engine.pending_payment().is_some()
            || engine.pending_trigger_order_decision().is_some()
        {
            let mut native = crate::player_view_sequence_tests::checkpoint(engine);
            advance(&mut native);
            advance(&mut root);
            for recipient in engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    native.semantic_reference_graph(recipient).unwrap()
                );
            }
        }
    }
}

// No printed card has this exact hypothetical ability shape.
#[test]
fn independent_printed_instances_remain_distinct() {
    let source = include_bytes!("testdata/conspire-independent-instances.mtg");
    let check = include_str!("testdata/conspire-independent-instances.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "conspire-independent-instances",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "conspire-independent-instances",
        crate::ExecutionPath::PlayerView,
    );
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(recipient.code, 0, "{:?}", recipient.output);
    assert_eq!(output.as_bytes(), recipient.output.as_slice());
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}
