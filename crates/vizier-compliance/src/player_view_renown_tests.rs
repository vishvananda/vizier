//! Renown keeps its public incarnation designation through recipient roots.
use crate::player_view_retained_cost_tests::{compare_cases, roots::truth};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

#[test]
fn renown_foundation_and_designation_roundtrip_for_both_recipients() {
    crate::renown_cascade_packet_tests::assigned_renown_compositions();
    compare_cases(&[
        ("sets/ORI/knight-of-the-pilgrim-s-road", 0),
        ("sets/ORI/firefiend-elemental", 0),
        ("sets/ORI/stalwart-aven", 0),
        ("sets/ORI/rhox-maulers", 0),
        ("sets/JOU/blinding-flare", 1),
        ("foundation/03-combat/renown-one", 0),
        ("foundation/03-combat/renown-two-trample", 0),
        ("foundation/03-combat/renown-double-strike-once", 0),
        ("foundation/03-combat/renown-blocked-near-miss", 0),
        ("foundation/03-combat/renown-zero-damage-near-miss", 0),
        ("foundation/03-combat/renown-preexisting-counters", 0),
        ("foundation/03-combat/renown-same-incarnation", 0),
        ("foundation/03-combat/renown-new-incarnation", 0),
    ]);
    let source = include_str!("../../../compliance/cases/foundation/03-combat/renown-one.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Topan Freeblade",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "Renown root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    let engine = executed.fixture.engine;
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let root = MagicEngine::from_semantic_graph(
            MatchId([112; 16]),
            [112; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth(&engine, &graph),
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        assert_eq!(graph.battlefield[0].designations.len(), 1);
        for mutation in 0..4 {
            let mut forged = decoded.clone();
            let designation = &mut forged.battlefield[0].designations[0];
            match mutation {
                0 => designation.value = vizier_magic::state::TypedValue::Bool(false),
                1 => designation.slot = 1,
                2 => {
                    designation.source =
                        vizier_magic::SemanticCostSource::Rule(vizier_magic::state::RuleTag(70137));
                }
                _ => designation.kind = vizier_magic::state::CHOSEN_CREATURE_TYPE_DESIGNATION,
            }
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([113; 16]),
                    [113; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &truth(&engine, &graph),
                )
                .is_err(),
                "forged renown {mutation} was admitted"
            );
        }
    }
}

// Neither Renown 0 nor duplicate Renown is printed in the pinned release.
#[test]
fn hypothetical_renown_amount_and_instances_keep_their_proofs() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "renown-zero-amount",
            include_bytes!("testdata/renown-zero-amount.mtg"),
            include_str!("testdata/renown-zero-amount.check"),
        ),
        (
            "renown-multiple-instances",
            include_bytes!("testdata/renown-multiple-instances.mtg"),
            include_str!("testdata/renown-multiple-instances.check"),
        ),
    ];
    let mut run =
        crate::adapter::fixture_session_for_sources(&cases.map(|(_, source, _)| source)).unwrap();
    for (name, source, check) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        let output = String::from_utf8(native.output).unwrap();
        assert_eq!(native.code, 0, "{name}: {output}");
        assert_eq!(recipient.code, 0, "{name}: {:?}", recipient.output);
        assert_eq!(output.as_bytes(), recipient.output.as_slice(), "{name}");
        for fact in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
        if name == "renown-zero-amount" {
            assert!(
                !output
                    .lines()
                    .any(|line| line.starts_with("$subject.counter[")),
                "{output}"
            );
        }
    }
    let source = include_str!("testdata/renown-zero-amount.mtg");
    let parsed = crate::parse_input(source, "zero Renown designation").unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    let engine = executed.fixture.engine;
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(graph.battlefield[0].designations.len(), 1);
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([114; 16]),
            [114; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth(&engine, &graph),
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}
