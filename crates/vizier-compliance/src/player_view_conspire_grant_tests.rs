//! Issued conspire elections from static grants survive both recipient boundaries.
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

pub(crate) fn grants_and_exemplar_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/conspire-grant-instant", 0),
        ("foundation/02-casting/conspire-grant-sorcery", 0),
        ("foundation/02-casting/conspire-grant-artifact-copy", 0),
        ("foundation/02-casting/conspire-grant-enchantment-copy", 0),
    ]);
}

pub(crate) fn independent_grants_and_retargeting_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/conspire-grant-multiple-grants", 0),
        ("foundation/02-casting/conspire-grant-partial-grants", 0),
        (
            "foundation/02-casting/conspire-grant-printed-and-granted",
            0,
        ),
        ("foundation/02-casting/conspire-grant-source-left", 0),
        ("foundation/02-casting/conspire-grant-new-target", 0),
        ("sets/ECL/raiding-schemes", 0),
    ]);
}

pub(crate) fn grant_domains_and_refusals_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/conspire-grant-absent", 0),
        ("foundation/02-casting/conspire-grant-opponent", 0),
        ("foundation/02-casting/conspire-grant-creature-near-miss", 0),
        ("foundation/02-casting/conspire-grant-declined", 0),
        ("foundation/02-casting/conspire-grant-colorless", 1),
        ("foundation/02-casting/conspire-grant-wrong-color", 1),
        ("foundation/02-casting/conspire-grant-instant-sorcery", 0),
        (
            "foundation/02-casting/conspire-grant-instant-sorcery-sorcery",
            0,
        ),
    ]);
}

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
        !matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ),
        "{outcome:?}"
    );
}

fn advance(engine: &mut MagicEngine) {
    if let Some(payment) = engine.pending_payment() {
        let choice = payment.replicate_available.first().map_or_else(
            || ManaPaymentChoice::AutoPay {
                sacrifices: payment.sacrifices.clone(),
            },
            |ability| ManaPaymentChoice::Replicate { ability: *ability },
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
            rebuilt.unwrap_or_else(|error| panic!("grant recipient {viewer:?}: {error:?}"));
        for recipient in engine.players() {
            assert_eq!(
                root.semantic_reference_graph(recipient).unwrap(),
                engine.semantic_reference_graph(recipient).unwrap()
            );
        }
        if !graph.stack.is_empty()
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

pub(crate) fn elected_grants_rebuild_and_execute_from_both_recipient_roots() {
    for (source, life) in [
        (
            // Keep the original untargeted root sequence: printed copies
            // require an additional retarget choice, covered separately above.
            include_str!("testdata/conspire-grant-root-instant.mtg"),
            26,
        ),
        (
            include_str!("testdata/conspire-grant-root-multiple.mtg"),
            29,
        ),
    ] {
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
        for _ in 0..24 {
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
        let facts = graph.players.iter().find(|p| p.id == payer).unwrap();
        assert_eq!(facts.life.get(), life);
        assert_eq!(facts.turn_usage.spells_cast.get(), 1);
    }
}

// No printed card has this exact hypothetical ability shape.
#[test]
fn unrestricted_grant_applies_to_creature_spells() {
    let source = include_bytes!("testdata/conspire-grant-all-spells.mtg");
    let check = include_str!("testdata/conspire-grant-all-spells.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "conspire-grant-all-spells",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "conspire-grant-all-spells",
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

#[test]
fn printed_noncreature_grant_does_not_replace_the_narrower_grant_proofs() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "private.conspire.instant_in_narrow_domain",
            include_bytes!("testdata/conspire-grant-instant-sorcery-original.mtg").as_slice(),
            include_str!("testdata/conspire-grant-instant-sorcery-original.check"),
        ),
        (
            "private.conspire.sorcery_domain_positive",
            include_bytes!("testdata/conspire-grant-instant-sorcery-sorcery-original.mtg")
                .as_slice(),
            include_str!("testdata/conspire-grant-instant-sorcery-sorcery-original.check"),
        ),
    ]);
}
