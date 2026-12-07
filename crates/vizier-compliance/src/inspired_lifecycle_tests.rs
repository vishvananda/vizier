//! Source untap effects retain the exact source incarnation through resolution.
use crate::{
    CaseCategory, build_fixture, compile_fixture_pack, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn run(actions: &str) -> String {
    let source = format!(
        r#"
compliance = 3;
id = "foundation.inspired.integration_lifecycle";
case = "Concurrent inspired sources and departed source incarnations";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @device {{ name = "Generic Untap Device"; types = [artifact]; oracle_text = "{{0}}: Untap target creature.\n{{0}}: Tap target creature."; }}
  card @pump {{ name = "Generic Inspired Pump"; types = [creature]; power = 2; toughness = 3; oracle_text = "Inspired — Whenever this creature becomes untapped, it gets +2/+0 until end of turn."; }}
  card @bounce {{ name = "Generic Return Device"; types = [artifact]; oracle_text = "{{0}}: Return target creature to its owner's hand."; }}
}}
state {{
  card @device as $device {{ owner = A; zone = battlefield; }}
  card @bounce as $bounce {{ owner = A; zone = battlefield; }}
  card @pump as $first {{ owner = A; zone = battlefield; tapped = true; }}
  card @pump as $second {{ owner = A; zone = battlefield; tapped = true; }}
}}
actions {{ {actions} }}
"#
    );
    let parsed = parse_input(&source, "inspired-lifecycle.mtg").unwrap();
    let pack = compile_fixture_pack(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(output.lines().any(|line| line == *fact), "{fact}: {output}");
    }
}

#[test]
fn inspired_concurrent_pumps_repeat_without_affecting_other_instances() {
    let output = run("A activate $device ability printed 1 targeting $first;
         A activate $device ability printed 1 targeting $second;
         A activate $device ability printed 2 targeting $first;
         A activate $device ability printed 1 targeting $first;");
    facts(&output, &["$first.power = 6;", "$second.power = 4;"]);
}

#[test]
fn inspired_pending_and_resolved_pumps_do_not_follow_a_returned_source() {
    for pending in [false, true] {
        let untap = if pending {
            // Resolve only the untap activation, retaining the inspired trigger.
            "A activate $device ability printed 1 targeting $first hold;
             A pass priority; B pass priority;"
        } else {
            "A activate $device ability printed 1 targeting $first;"
        };
        let output = run(&format!(
            "{untap}
             A activate $bounce ability printed 1 targeting $first;
             A cast $first as $returned;
             A activate $device ability printed 1 targeting $second;"
        ));
        facts(
            &output,
            &[
                "$first.zone = battlefield;",
                "$first.power = 2;",
                "$second.power = 4;",
            ],
        );
    }
}

#[test]
fn inspired_foundation_and_named_exemplars_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/06-triggers/inspired-source-untap-effects", 0),
        ("foundation/06-triggers/inspired-untap-step", 0),
        ("foundation/06-triggers/inspired-pump-expires", 0),
        ("sets/BNG/oreskos-sun-guide", 0),
        ("sets/BNG/sphinx-s-disciple", 0),
        ("sets/BNG/pheres-band-tromper", 0),
        ("sets/BNG/kragma-butcher", 0),
    ]);
}

#[test]
fn inspired_pending_trigger_and_effect_rebuild_for_both_recipients() {
    let template =
        include_str!("../../../compliance/cases/foundation/06-triggers/inspired-pump-expires.mtg");
    let setup = template.split_once("actions {").unwrap().0;
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    for actions in [
        "",
        "A activate $device ability printed 3 targeting $pump hold;",
        "A activate $device ability printed 3 targeting $pump hold;
         A pass priority; B pass priority;",
        "A activate $device ability printed 3 targeting $pump hold;
         A pass priority; B pass priority; A pass priority; B pass priority;",
    ] {
        let parsed_actions = if actions.is_empty() {
            "A pass priority;"
        } else {
            actions
        };
        let source = format!("{setup}actions {{ {parsed_actions} }}");
        let parsed = parse_input(&source, "inspired-root.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        if actions.is_empty() {
            input.actions.clear();
        }
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let engine = &executed.fixture.engine;
        for viewer in engine.players() {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded = vizier_magic_wire::decode_reference_graph(
                &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let hypothesis = crate::player_view_retained_cost_tests::roots::truth(engine, &graph);
            let rebuilt = vizier_magic::MagicEngine::from_semantic_graph(
                vizier_core::MatchId([94; 16]),
                [94; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap();
            for recipient in engine.players() {
                assert_eq!(
                    rebuilt.semantic_reference_graph(recipient).unwrap(),
                    engine.semantic_reference_graph(recipient).unwrap(),
                    "{actions}"
                );
            }
        }
    }
}
