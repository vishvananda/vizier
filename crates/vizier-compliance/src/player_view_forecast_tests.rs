//! Paired native/issued-recipient execution, with independent roots at every action.
use crate::ExecutionPath;

fn compare(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|(case, expected)| {
            let relative = format!("compliance/cases/{case}.mtg");
            let source = if *case == "foundation/forecast/battlefield" {
                include_str!("testdata/forecast-battlefield-probe.mtg").to_owned()
            } else {
                std::fs::read_to_string(root.join(&relative)).unwrap()
            };
            let audited = source.replace(
                "\"forecast\"",
                "\"forecast\", \"boundary:recipient-root-order\"",
            );
            assert_ne!(source, audited);
            (relative, source, audited, *expected)
        })
        .collect::<Vec<_>>();
    let bytes = sources
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/forecast-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&bytes, &oracle).unwrap();
    let mut failures = Vec::new();
    for (relative, source, audited, expected) in sources {
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        let recipient = run(audited.as_bytes(), &relative, ExecutionPath::PlayerView);
        if native.code != expected
            || recipient.code != expected
            || (expected == 0 && native.output != recipient.output)
        {
            failures.push(format!(
                "{relative}: expected {expected}; native {}: {}; recipient {}: {}",
                native.code,
                if native.code == expected {
                    "expected outcome".into()
                } else {
                    String::from_utf8_lossy(&native.output).into_owned()
                },
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn forecast_foundations_agree_through_player_view() {
    compare(&[
        ("foundation/forecast/card-reveal", 0),
        ("foundation/forecast/creature-reveal", 0),
        ("foundation/forecast/delayed-damage", 0),
    ]);
}

#[test]
fn forecast_refusals_agree_through_player_view() {
    compare(&[
        ("foundation/forecast/wrong-step", 1),
        ("foundation/forecast/opponents-upkeep", 1),
        ("foundation/forecast/battlefield", 1),
        ("foundation/forecast/unpaid", 1),
        ("foundation/forecast/once-each-turn", 1),
    ]);
}

#[test]
fn forecast_exemplars_agree_through_player_view() {
    compare(&[
        ("sets/FUT/spirit-en-dal", 0),
        ("sets/DIS/steeling-stance", 0),
        ("sets/DIS/plumes-of-peace", 0),
        ("sets/DIS/paladin-of-prahv", 0),
    ]);
}
