//! Source-only draw triggers preserve their roots without disclosing private draws.
use vizier_core::PlayerId;
use vizier_magic::{
    MagicCommand, MagicEngine, ManaPaymentChoice, PaymentSelection, SemanticReferenceGraph,
    SemanticTriggerCapture, Target,
};

use crate::player_view_sequence_tests::{checkpoint, pass, ready, rebuild, submit};

const FASTING: &str = include_str!("../../../compliance/cases/sets/DRK/fasting.mtg");

#[test]
fn source_only_draw_trigger_agrees_through_player_view() {
    crate::player_view_alliance_tests::foundation_and_exemplars_agree_through_player_view();
    // Execute every original action, including the accepted replacement and
    // the later spell draw. The independent-root fixtures below decline it.
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/DRK/fasting", 0)]);
}

fn setup_source() -> String {
    // This is a separate root fixture, not a shortened compliance execution.
    // A single foreign hand card gives an explicit anonymous-draw hypothesis.
    let setup = FASTING.split_once("\nactions {").unwrap().0;
    setup.replace(
        "  card \"Reach Through Mists\" as $draw_spell { owner = A; zone = hand; }\n",
        "",
    ) + "\nactions { A pass priority; }\n"
}

fn drawn_trigger(source: &str) -> MagicEngine {
    let mut fixture = ready(source);
    for _ in 0..8 {
        if fixture.engine.pending_replacement_decision().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    let pending = fixture
        .engine
        .pending_replacement_decision()
        .expect("draw replacement");
    submit(
        &mut fixture.engine,
        pending.player,
        MagicCommand::ChooseReplacement {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            option: 0,
        },
    );
    let graph = fixture
        .engine
        .semantic_reference_graph(pending.player)
        .unwrap();
    assert!(graph.stack.iter().any(|entry| {
        entry
            .references
            .triggered
            .as_ref()
            .is_some_and(|trigger| trigger.captures.is_empty())
    }));
    assert_eq!(graph.recipient_hand.len(), 1);
    checkpoint(&fixture.engine)
}

fn captures(graph: &mut SemanticReferenceGraph) -> &mut Vec<SemanticTriggerCapture> {
    &mut graph
        .stack
        .iter_mut()
        .find_map(|entry| entry.references.triggered.as_mut())
        .unwrap()
        .captures
}

#[test]
fn unused_draw_capture_roots_preserve_both_recipients_and_reject_forgery() {
    let initial = setup_source();
    let switched = initial
        .replace("active = A", "active = B")
        .replace("upcoming = [B, A]", "upcoming = [A, B]")
        .replace(
            "holder = A; started_with = A",
            "holder = B; started_with = B",
        )
        .replace("owner = A; controller = A", "owner = B; controller = B")
        .replace("owner = A; zone = library", "owner = B; zone = library");
    for source in [
        initial.clone(),
        switched,
        initial.replace(
            "player B { life = 20; }",
            "player B { life = 20; }\n  player C { life = 20; }",
        ),
    ] {
        let engine = drawn_trigger(&source);
        for viewer in engine.players() {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let mut native = checkpoint(&engine);
            let mut root = rebuild(&engine, &graph).expect("independent unused-capture root");
            for _ in 0..engine.players().len() {
                for recipient in engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
                pass(&mut native);
                pass(&mut root);
            }
            for recipient in engine.players() {
                assert_eq!(
                    native.semantic_reference_graph(recipient).unwrap(),
                    root.semantic_reference_graph(recipient).unwrap()
                );
            }
            assert!(
                native
                    .semantic_reference_graph(viewer)
                    .unwrap()
                    .stack
                    .is_empty()
            );
            for replacement in [
                vec![SemanticTriggerCapture::UnusedObject],
                vec![SemanticTriggerCapture::UnusedObject; 2],
                vec![SemanticTriggerCapture::Player(viewer)],
            ] {
                let mut forged = graph.clone();
                *captures(&mut forged) = replacement;
                assert!(rebuild(&engine, &forged).is_err());
            }
            let mut forged = graph.clone();
            let trigger = forged
                .stack
                .iter_mut()
                .find_map(|entry| entry.references.triggered.as_mut())
                .unwrap();
            trigger.definition = engine
                .card_pack()
                .catalog()
                .abilities
                .iter()
                .find(|ability| {
                    ability.owner
                        == engine
                            .card_pack()
                            .catalog()
                            .ability(trigger.definition)
                            .unwrap()
                            .owner
                        && ability.id != trigger.definition
                        && ability.trigger.is_some()
                })
                .unwrap()
                .id;
            assert!(
                rebuild(&engine, &forged).is_err(),
                "different pinned capture contract"
            );
        }
    }
}

#[test]
fn unused_draw_capture_hides_private_draw_identity() {
    crate::ki_counter_foundation_tests::combined_source_cast_and_counter_payment_agree_through_recipient_views();
    let left = drawn_trigger(&setup_source());
    let right = drawn_trigger(&setup_source().replace("\"Mountain\"", "\"Forest\""));
    assert_ne!(
        left.semantic_reference_graph(PlayerId(1))
            .unwrap()
            .recipient_hand,
        right
            .semantic_reference_graph(PlayerId(1))
            .unwrap()
            .recipient_hand
    );
    let graph = left.semantic_reference_graph(PlayerId(2)).unwrap();
    assert_eq!(graph, right.semantic_reference_graph(PlayerId(2)).unwrap());
    let mut roots = [
        rebuild(&left, &graph).unwrap(),
        rebuild(&right, &graph).unwrap(),
    ];
    for _ in 0..2 {
        pass(&mut roots[0]);
        pass(&mut roots[1]);
    }
    assert_eq!(
        roots[0].semantic_reference_graph(PlayerId(2)).unwrap(),
        roots[1].semantic_reference_graph(PlayerId(2)).unwrap()
    );
}

#[test]
fn consumed_event_capture_rejects_unused_object_marker() {
    crate::ki_counter_foundation_tests::numeric_counter_costs_and_target_counts_agree_through_recipient_views();
    let canonical = include_str!(
        "../../../compliance/cases/sets/2ED/dingus-egg-damages-last-land-controller.mtg"
    );
    let source = canonical.split_once("\nactions {").unwrap().0.replace("state {", "state {\n  card \"Stone Rain\" as $rain { owner = A; zone = hand; }\n  mana A = { red: 3 };") + "\nactions { A pass priority; }\n";
    let mut fixture = ready(&source);
    let player = fixture.players["A"];
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::CastSpell {
            object: fixture.objects["rain"],
        },
    );
    let targets = fixture.engine.pending_target_decision().unwrap();
    let command = targets
        .choose_single(Target::Object(fixture.objects["land"]))
        .unwrap();
    submit(&mut fixture.engine, player, command);
    let pending = fixture.engine.pending_payment().unwrap();
    // Pay three explicit red pool picks; no source-order search belongs here.
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0, 0, 0],
                ..Default::default()
            }),
        },
    );
    for _ in 0..2 {
        pass(&mut fixture.engine);
    }
    for viewer in fixture.engine.players() {
        let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
        assert!(matches!(
            graph.stack[0]
                .references
                .triggered
                .as_ref()
                .unwrap()
                .captures
                .as_slice(),
            [SemanticTriggerCapture::Object(_)]
        ));
        let mut root = rebuild(&fixture.engine, &graph).expect("used captured-controller root");
        let mut forged = graph;
        *captures(&mut forged) = vec![SemanticTriggerCapture::UnusedObject];
        assert!(rebuild(&fixture.engine, &forged).is_err());
        let mut native = checkpoint(&fixture.engine);
        for _ in 0..2 {
            pass(&mut native);
            pass(&mut root);
        }
        for recipient in fixture.engine.players() {
            assert_eq!(
                native.semantic_reference_graph(recipient).unwrap(),
                root.semantic_reference_graph(recipient).unwrap()
            );
        }
        assert_eq!(
            native
                .state()
                .active_flow_context()
                .unwrap()
                .instance()
                .players
                .get(&fixture.players["B"])
                .unwrap()
                .life
                .get(),
            18
        );
    }
}
