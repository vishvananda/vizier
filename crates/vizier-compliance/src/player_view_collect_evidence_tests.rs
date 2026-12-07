#[test]
fn evidence_casting_agrees_through_recipient_boundaries() {
    crate::player_view_collect_evidence_additional_tests::mandatory_evidence_payments_agree_through_both_recipient_views();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/collect-evidence-alternative-cost", 0),
        ("sets/MKM/axebane-ferox", 0),
        ("sets/MKM/conspiracy-unraveler", 0),
        ("sets/MKM/evidence-examiner", 0),
        ("sets/MKM/sample-collector", 0),
        ("sets/OTJ/explosive-derailment", 0),
        ("foundation/06-stack/collect-evidence-step-paid", 0),
        ("foundation/06-stack/collect-evidence-step-declined", 0),
        ("foundation/06-stack/collect-evidence-reflexive-paid", 0),
        ("foundation/06-stack/collect-evidence-reflexive-declined", 0),
    ]);
}

use vizier_core::{ActorId, ClientCommandId};
use vizier_magic::state::ModeId;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

fn advance(engine: &mut MagicEngine) {
    let (player, command) = if let Some(pending) = engine.pending_mode_decision() {
        let modes = if pending.modes.contains(&ModeId(701_592)) {
            vec![ModeId(701_592)]
        } else {
            vec![ModeId(2), ModeId(1)]
        };
        (
            pending.player,
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes,
            },
        )
    } else if let Some(pending) = engine.pending_object_group_decision() {
        (
            pending.player,
            MagicCommand::ChooseObjectGroup {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                objects: pending.candidates.clone(),
            },
        )
    } else if let Some(pending) = engine.pending_payment() {
        (
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        )
    } else {
        crate::player_view_sequence_tests::pass(engine);
        return;
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().unwrap_or(ClientCommandId(500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    assert!(!matches!(
        engine.submit(meta, command),
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ));
}

#[test]
fn evidence_spree_selections_survive_independent_recipient_roots() {
    crate::player_view_collect_evidence_additional_tests::mandatory_evidence_refusals_agree_through_both_recipient_views();
    // This deliberately combines two independently selected costs, a synthetic
    // source shape that is not present in the printed standalone case.
    let original = include_str!("testdata/collect-evidence-spree-original.mtg");
    assert!(original.contains("types = [creature]; power = 2; toughness = 3;"));
    let source = original
        .replace("types = [creature]; power = 2; toughness = 3;", "types = [sorcery]; oracle_text = \"Spree\\n+ {1} — You gain 2 life.\\n+ {2} — You gain 3 life.\";")
        .replace("priority { holder", "mana A = { colorless: 3 };\n  priority { holder");
    let mut fixture = crate::player_view_sequence_tests::ready(&source);
    let player = fixture.players["A"];
    let meta = MagicCommandMeta {
        match_id: fixture.engine.match_id(),
        command_id: ClientCommandId(900),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: fixture.engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        fixture.engine.submit(
            meta,
            MagicCommand::CastSpell {
                object: fixture.objects["spell"]
            }
        ),
        MagicOutcome::SuspendedModes(_)
    ));
    for boundary in 1..=7 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            if boundary == 3 && viewer == player {
                for defect in 0..3 {
                    let mut changed = graph.clone();
                    let (minimum, selected) = changed
                        .pending_modes
                        .as_mut()
                        .unwrap()
                        .collect_evidence
                        .as_mut()
                        .unwrap();
                    match defect {
                        0 => selected.clear(),
                        1 => selected.push(selected[0]),
                        2 => *minimum = 1,
                        _ => unreachable!(),
                    }
                    assert!(matches!(
                        crate::player_view_sequence_tests::rebuild(&fixture.engine, &changed),
                        Err(vizier_magic::SimulationError::InvalidObservation)
                    ));
                }
            }
            let root = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if viewer != player && boundary < 5 {
                assert!(matches!(
                    root,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ));
                continue;
            }
            let mut root =
                root.unwrap_or_else(|error| panic!("evidence boundary {boundary}: {error:?}"));
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary < 7 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&fixture.engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        root.semantic_reference_graph(recipient).unwrap(),
                        native.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary < 7 {
            advance(&mut fixture.engine);
        }
    }
    assert_eq!(
        fixture
            .engine
            .semantic_reference_graph(player)
            .unwrap()
            .players
            .iter()
            .find(|row| row.id == player)
            .unwrap()
            .life
            .get(),
        25
    );
}

#[test]
fn printed_activated_evidence_notifies_only_the_paid_collection_controller() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/05-effects/collect-evidence-activated-observed-once",
            0,
        ),
        (
            "foundation/05-effects/collect-evidence-activated-ordinary-exile-near-miss",
            0,
        ),
    ]);
}

#[test]
fn exact_hypothetical_activated_evidence_events_remain_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "two chosen cards qualify as evidence and only the payer observes it",
            include_bytes!("testdata/collect-evidence-activated-observed-once-original.mtg"),
            include_str!("testdata/collect-evidence-activated-observed-once-original.check"),
        ),
        (
            "ordinary exile payment of the same graveyard cards is not collecting",
            include_bytes!(
                "testdata/collect-evidence-activated-ordinary-exile-near-miss-original.mtg"
            ),
            include_str!(
                "testdata/collect-evidence-activated-ordinary-exile-near-miss-original.check"
            ),
        ),
    ]);
}
