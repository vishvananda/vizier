//! Native, recipient, checkpoint and independent-root proofs for the shared blight rule.
use crate::player_view_sequence_tests::{checkpoint, pass, rebuild, submit};
use prost::Message;
use vizier_magic::{MagicCommand, SemanticObjectChoiceOrigin};

#[test]
fn standalone_node_blight_trigger_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "blight a controlled creature",
            include_bytes!("testdata/generic-node-blight-trigger.mtg"),
            include_str!("testdata/generic-node-blight-trigger.check"),
        ),
        (
            "no controlled creature",
            include_bytes!("testdata/generic-node-blight-trigger-empty.mtg"),
            include_str!("testdata/generic-node-blight-trigger-empty.check"),
        ),
    ]);
}

#[test]
fn node_blight_cost_agrees_across_recipient_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "pay blight",
            include_bytes!("testdata/generic-node-blight-cost.mtg"),
            include_str!("testdata/generic-node-blight-cost.check"),
        ),
        (
            "cannot blight opponent's creature",
            include_bytes!("testdata/generic-node-blight-cost-opponent.mtg"),
            "illegal;\n",
        ),
    ]);
}

fn ready(source: &str) -> crate::BuiltFixture {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Mountain",
        "Chaos Spewer",
        "Dwarven Trader",
        "Elvish Lookout",
        "Great-Horn Krushok",
        "Gristle Glutton",
        "Sinister Gnarlbark",
        "Urza's Bauble",
        "Welding Jar",
    ])
    .expect("blight fixture compiler");
    let parsed = crate::parse_input(source, "blight.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    crate::build_fixture(&input, pack).unwrap()
}

fn blight_foundations_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/blight/cost-two", 0),
        ("foundation/blight/cost-opponent", 1),
        ("foundation/blight/cost-noncreature", 1),
        ("foundation/blight/cost-no-creature", 1),
        ("foundation/blight/draw-before-choice", 0),
        ("foundation/blight/entry-declined", 0),
        ("foundation/blight/entry-paid", 0),
        ("foundation/blight/cost-source-dies", 0),
        ("foundation/blight/empty-hand", 0),
        ("foundation/blight/draw-no-creature", 0),
    ]);
}

fn blight_choice_rebuilds_after_draw_without_repeating_it() {
    let fixture = ready(include_str!(
        "../../../compliance/cases/foundation/blight/draw-before-choice.mtg"
    ));
    let mut engine = fixture.engine;
    for _ in 0..4 {
        pass(&mut engine);
    }
    let pending = engine
        .pending_object_choice_decision()
        .expect("blight choice");
    assert_eq!(pending.candidates.len(), 2);
    assert!(pending.candidates.contains(&fixture.objects["body"]));
    assert!(pending.candidates.contains(&fixture.objects["subject"]));
    assert_eq!(engine.hidden_zone_cards(fixture.players["A"]).1.len(), 1);
    for viewer in engine.players() {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        if viewer != pending.player {
            assert!(
                graph.pending_object_choice.is_none(),
                "choices are chooser-scoped"
            );
            continue;
        }
        let choice = graph.pending_object_choice.as_ref().expect("choice origin");
        assert_eq!(choice.origin, SemanticObjectChoiceOrigin::EvaluatedBlight);
        let bytes = vizier_magic_wire::encode_reference_graph(&graph).unwrap();
        let message =
            vizier_protocol::vizier::recipient::v1::ReferenceGraph::decode(bytes.as_slice())
                .unwrap();
        for origin in [9, u32::MAX] {
            let mut forged = message.clone();
            forged.pending_object_choice.as_mut().unwrap().origin = origin;
            assert!(
                vizier_magic_wire::decode_reference_graph(
                    &forged.encode_to_vec(),
                    engine.card_pack()
                )
                .is_err()
            );
        }
        let mut forged = message;
        forged
            .pending_object_choice
            .as_mut()
            .unwrap()
            .populate_remaining = 1;
        assert!(
            vizier_magic_wire::decode_reference_graph(&forged.encode_to_vec(), engine.card_pack())
                .is_err()
        );

        let mut root = rebuild(&engine, &graph).expect("independent blight root");
        let mut native = checkpoint(&engine);
        for position in [&mut native, &mut root] {
            let pending = position.pending_object_choice_decision().unwrap();
            submit(
                position,
                pending.player,
                MagicCommand::ChooseObject {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    object: pending.candidates[0],
                },
            );
            assert!(position.pending_object_choice_decision().is_none());
            assert_eq!(position.hidden_zone_cards(fixture.players["A"]).1.len(), 1);
        }
        assert_eq!(
            root.semantic_reference_graph(viewer).unwrap(),
            native.semantic_reference_graph(viewer).unwrap()
        );
        for mutate in [0, 1, 2, 3, 4] {
            let mut forged = graph.clone();
            let choice = forged.pending_object_choice.as_mut().unwrap();
            match mutate {
                0 => {
                    choice.candidates.clear();
                }
                1 => {
                    choice.chosen = choice.candidates.clone();
                }
                2 => {
                    choice.decision_player = engine
                        .players()
                        .into_iter()
                        .find(|p| *p != pending.player)
                        .unwrap();
                }
                3 => choice.origin = SemanticObjectChoiceOrigin::EvaluatedDrawCast,
                4 => {
                    choice.origin = SemanticObjectChoiceOrigin::EvaluatedCloakSubset {
                        mode_position: None,
                    }
                }
                _ => unreachable!(),
            }
            assert!(
                vizier_magic::MagicEngine::from_semantic_graph(
                    vizier_core::MatchId([246; 16]),
                    [246; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &crate::player_view_sequence_tests::truth(&engine, &forged),
                )
                .is_err()
            );
        }
    }
}

fn blight_source_can_die_as_a_cost_before_its_ability_resolves() {
    let source = include_str!("../../../compliance/cases/foundation/blight/cost-source-dies.mtg");
    let fixture = ready(source);
    let parsed = crate::parse_input(source, "blight.mtg").unwrap();
    let input = crate::elaborate_input(parsed, fixture.engine.card_pack()).unwrap();
    vizier_magic::fault_capture::arm();
    let executed = crate::execute_fixture(fixture, &input);
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    let executed = executed.unwrap_or_else(|e| panic!("{notes:?}: {e:?}"));
    assert_eq!(
        executed.report.category,
        crate::CaseCategory::Legal,
        "{notes:?}: {:?}",
        executed.report
    );
}

fn choose_cost(engine: &mut vizier_magic::MagicEngine) {
    let pending = engine.pending_payment().unwrap();
    submit(
        engine,
        pending.player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::AutoPay {
                sacrifices: vec![pending.sacrifices[0]],
            },
        },
    );
}

fn blight_payment_and_conditional_discard_rebuild_independently() {
    let source = include_str!("../../../compliance/cases/foundation/blight/empty-hand.mtg")
        .replace(
            "state {",
            "state {\n  card oracle \"17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24\" as $discard { owner = A; zone = hand; }",
        );
    let fixture = ready(&source);
    let mut engine = fixture.engine;
    submit(
        &mut engine,
        fixture.players["A"],
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source: fixture.objects["subject"],
                ability_ordinal: 0,
            },
        },
    );
    let viewer = fixture.players["A"];
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    assert!(graph.pending_payment.is_some());
    let mut root = rebuild(&engine, &graph).expect("blight cost root");
    for position in [&mut engine, &mut root] {
        choose_cost(position);
    }
    assert_eq!(
        engine.semantic_reference_graph(viewer).unwrap(),
        root.semantic_reference_graph(viewer).unwrap()
    );
    pass(&mut engine);
    pass(&mut engine);
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().origin,
        SemanticObjectChoiceOrigin::EvaluatedDiscard
    );
    let mut root = rebuild(&engine, &graph).expect("conditional discard root");
    for position in [&mut engine, &mut root] {
        let pending = position.pending_object_choice_decision().unwrap();
        submit(
            position,
            pending.player,
            MagicCommand::ChooseObject {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                object: pending.candidates[0],
            },
        );
    }
    assert_eq!(
        engine.semantic_reference_graph(viewer).unwrap(),
        root.semantic_reference_graph(viewer).unwrap()
    );
}

fn declined_entry_blight_keeps_its_owner_across_work_slices_and_root_rebuild() {
    let source = include_str!("../../../compliance/cases/foundation/blight/entry-declined.mtg");
    let fixture = ready(source);
    let mut engine = fixture.engine;
    engine.set_work_budget(1).unwrap();
    let viewer = fixture.players["A"];
    submit(
        &mut engine,
        viewer,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    let casting = engine
        .pending_payment()
        .expect("Chaos Spewer casting payment");
    submit(
        &mut engine,
        casting.player,
        MagicCommand::ChoosePayment {
            decision_id: casting.id,
            decision_revision: casting.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::AutoPay {
                sacrifices: Vec::new(),
            },
        },
    );
    for _ in 0..8 {
        if engine.pending_payment().is_some() {
            break;
        }
        pass(&mut engine);
    }
    let pending = engine.pending_payment().expect("optional entry payment");
    submit(
        &mut engine,
        pending.player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::Cancel,
        },
    );
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().origin,
        SemanticObjectChoiceOrigin::EvaluatedBlight
    );
    let mut root = rebuild(&engine, &graph).expect("declined entry root");
    for position in [&mut engine, &mut root] {
        let pending = position.pending_object_choice_decision().unwrap();
        submit(
            position,
            pending.player,
            MagicCommand::ChooseObject {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                object: pending.candidates[0],
            },
        );
    }
    assert_eq!(
        engine.semantic_reference_graph(viewer).unwrap(),
        root.semantic_reference_graph(viewer).unwrap()
    );
}

#[test]
fn printed_blight_contract_agrees_through_both_recipients() {
    blight_foundations_agree_through_player_view();
    blight_choice_rebuilds_after_draw_without_repeating_it();
    blight_source_can_die_as_a_cost_before_its_ability_resolves();
    blight_payment_and_conditional_discard_rebuild_independently();
    declined_entry_blight_keeps_its_owner_across_work_slices_and_root_rebuild();
}

#[test]
fn repeated_blight_payments_retain_distinct_paid_incarnations() {
    let source = include_str!("testdata/blight-repeated-cost-hypothetical.mtg");
    let fixture = ready(source);
    let mut engine = fixture.engine;
    let viewer = fixture.players["A"];
    for object in [fixture.objects["body"], fixture.objects["subject"]] {
        submit(
            &mut engine,
            viewer,
            MagicCommand::ActivateAbility {
                activation: vizier_magic::AbilityActivation {
                    source: fixture.objects["subject"],
                    ability_ordinal: 0,
                },
            },
        );
        let pending = engine.pending_payment().unwrap();
        submit(
            &mut engine,
            viewer,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: vizier_magic::ManaPaymentChoice::AutoPay {
                    sacrifices: vec![object],
                },
            },
        );
    }
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut root = rebuild(&engine, &graph)
            .expect("two retained blight payments reconstruct independently");
        let mut native = checkpoint(&engine);
        for _ in 0..4 {
            pass(&mut native);
            pass(&mut root);
        }
        assert_eq!(
            root.semantic_reference_graph(viewer).unwrap(),
            native.semantic_reference_graph(viewer).unwrap()
        );
    }
}

#[test]
fn hypothetical_blight_spell_requires_a_controlled_creature() {
    let cases: [(&str, &[u8], &str); 3] = [
        (
            "blight-spell-three",
            include_bytes!("testdata/blight-spell-three.mtg"),
            include_str!("testdata/blight-spell-three.check"),
        ),
        (
            "blight-spell-no-creature",
            include_bytes!("testdata/blight-spell-no-creature.mtg"),
            include_str!("testdata/blight-spell-no-creature.check"),
        ),
        (
            "blight-spell-opponent",
            include_bytes!("testdata/blight-spell-opponent.mtg"),
            include_str!("testdata/blight-spell-opponent.check"),
        ),
    ];
    let sources = cases.map(|(_, source, _)| source);
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        let expected = u8::from(check.starts_with("illegal;"));
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, name, path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, expected, "{name} {path:?}: {output}");
            if expected == 0 {
                for fact in check.lines() {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "{name} {path:?}: {fact}"
                    );
                }
            }
        }
    }
}
