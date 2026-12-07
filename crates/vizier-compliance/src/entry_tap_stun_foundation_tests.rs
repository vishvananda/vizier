//! Tap/counter composition reuses issued target handles and counter facts.
//! Root-order probes wire-round-trip both views and rebuild independent roots
//! at the initial state, target suspension, zone changes, and resolution.
use crate::ExecutionPath;

pub(crate) fn entry_tap_stun_foundations_agree_through_both_recipient_roots() {
    compare(&[
        "foundation/entry-tap-stun/already-tapped",
        "foundation/entry-tap-stun/explicit-untap-1",
        "foundation/entry-tap-stun/explicit-untap-2",
        "foundation/entry-tap-stun/natural-untap",
        "foundation/entry-tap-stun/no-ability",
        "foundation/entry-tap-stun/reject-artifact",
        "foundation/entry-tap-stun/reject-own",
        "foundation/entry-tap-stun/source-leaves",
        "foundation/entry-tap-stun/target-leaves",
        "foundation/entry-tap-stun/two-counters",
        "foundation/entry-tap-stun/untapped-retains-counter",
        "foundation/entry-tap-stun/untapped-target",
    ]);
}

pub(crate) fn entry_tap_stun_exemplars_agree_through_both_recipient_roots() {
    compare(&[
        "sets/DMU/frostfist-strider",
        "sets/MSC/shipwreck-patrol",
        "sets/SPE/alchemax-slayer-bots",
        "sets/TLA/rowdy-snowballers",
    ]);
}

fn compare(cases: &[&str]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let cases = cases
        .iter()
        .map(|case| {
            let source = std::fs::read_to_string(root.join(format!("{case}.mtg"))).unwrap();
            let check = std::fs::read_to_string(root.join(format!("{case}.check"))).unwrap();
            (*case, source, check)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/entry-tap-stun-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    let mut failures = Vec::new();
    for (case, source, check) in cases {
        let expected = u8::from(check.starts_with("illegal;"));
        let native = run(source.as_bytes(), case, ExecutionPath::Native);
        let audited = source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        let recipient = run(audited.as_bytes(), case, ExecutionPath::PlayerView);
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            if result.code != expected {
                failures.push(format!(
                    "{case} {path}: expected {expected}, got {}: {output}",
                    result.code
                ));
            } else if expected == 0 {
                for assertion in check.lines().filter(|line| !line.is_empty()) {
                    let matches = if let Some(fact) = assertion.strip_suffix(" = absent;") {
                        !output
                            .lines()
                            .any(|line| line.starts_with(&format!("{fact} = ")))
                    } else {
                        output.lines().any(|line| line == assertion)
                    };
                    if !matches {
                        failures.push(format!("{case} {path}: missing {assertion}: {output}"));
                    }
                }
            }
        }
        if expected == 0 && native.output != recipient.output {
            failures.push(format!("{case}: native and recipient observations differ"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
