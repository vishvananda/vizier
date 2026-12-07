//! Origin facts must survive both recipients' wire views and issued action/payment handles.
use crate::ExecutionPath;
use std::io::Write;
use std::process::{Command, Stdio};

const CHECK: &str = r"
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path.cwd() / 'compliance/runner'))
from mtg_compliance.check_format import deserialize_check
from mtg_compliance.expectation import compare_case_result
failures = []
for row in json.load(sys.stdin):
    expected = deserialize_check(row['check'].encode(), row['name'] + '.check')
    errors = compare_case_result(expected, row['code'], row['output'].encode(), row['name'])
    failures.extend(row['name'] + ': ' + error.message for error in errors)
print('\n'.join(failures))
sys.exit(bool(failures))
";

#[test]
fn foundations_and_exemplars_agree_through_both_recipients() {
    let cases = [
        "foundation/paradox/draw-graveyard",
        "foundation/paradox/draw-hand-near-miss",
        "foundation/paradox/draw-includes-self",
        "foundation/paradox/draw-exile-reset",
        "foundation/paradox/trigger-token",
        "foundation/paradox/trigger-counters",
        "foundation/paradox/trigger-counters-zero",
        "foundation/paradox/damage-opponents",
        "foundation/paradox/damage-zero",
        "sets/WHO/surge-of-brilliance",
        "sets/WHO/iraxxa-empress-of-mars",
        "sets/WHO/sisterhood-of-karn",
        "sets/WHO/impending-flux",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|name| {
            std::fs::read_to_string(root.join(format!("compliance/cases/{name}.mtg")))
                .unwrap()
                .replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        })
        .collect::<Vec<_>>();
    serialized_counter_roots(&sources[0]);
    let oracle = include_str!("../../../fixtures/cards/paradox-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &sources.iter().map(String::as_bytes).collect::<Vec<_>>(),
        &oracle,
    )
    .unwrap();
    let mut observations = Vec::new();
    for (name, source) in cases.iter().zip(&sources) {
        let check =
            std::fs::read_to_string(root.join(format!("compliance/cases/{name}.check"))).unwrap();
        let native = run(source.as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, ExecutionPath::PlayerView);
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            assert_eq!(
                result.code,
                0,
                "{name} {path}: {}",
                String::from_utf8_lossy(&result.output)
            );
            observations.push(serde_json::json!({
                "name": format!("{name} {path}"), "check": check, "code": result.code,
                "output": String::from_utf8_lossy(&result.output),
            }));
        }
        assert_eq!(
            native.output, recipient.output,
            "{name}: both recipient paths agree"
        );
    }
    let mut child = Command::new("python3")
        .args(["-B", "-c", CHECK])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&observations).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn serialized_counter_roots(source: &str) {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Forest",
        "Island",
        "Mountain",
        "Plains",
        "Swamp",
        "Moment's Peace",
        "Surge of Brilliance",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "paradox serialized counter roots").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let result = crate::execute_fixture_with_path(
        crate::build_fixture(&input, pack).unwrap(),
        &input,
        ExecutionPath::Native,
    )
    .unwrap();
    assert_eq!(
        result.report.category,
        crate::CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let engine = &result.fixture.engine;
    for viewer in [vizier_core::PlayerId(1), vizier_core::PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        assert_eq!(graph, decoded);
        let truth = crate::player_view_retained_cost_tests::roots::truth(engine, &graph);
        let rebuilt = vizier_magic::MagicEngine::from_semantic_graph(
            vizier_core::MatchId([233; 16]),
            [233; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth,
        )
        .unwrap();
        let after = rebuilt.semantic_reference_graph(viewer).unwrap();
        for player in [vizier_core::PlayerId(1), vizier_core::PlayerId(2)] {
            assert_eq!(
                after
                    .players
                    .iter()
                    .find(|row| row.id == player)
                    .unwrap()
                    .turn_usage
                    .nonhand_spells_cast
                    .get(),
                1
            );
        }
    }
}
