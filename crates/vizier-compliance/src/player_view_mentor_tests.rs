//! Paired recipient/native execution of the canonical mentor proof, with issued
//! target decisions, wire round trips, independent roots and checkpoint replay.
use crate::ExecutionPath;

#[test]
fn mentor_foundation_agrees_through_native_and_recipient_boundaries() {
    crate::annihilator_foundation_tests::attack_sacrifice_foundations_execute();
    compare(&[
        ("foundation/03-combat/mentor-equal-power-rejected", 1),
        ("foundation/03-combat/mentor-greater-power-rejected", 1),
        ("foundation/03-combat/mentor-idle-source-near-miss", 0),
        ("foundation/03-combat/mentor-lesser-power", 0),
        ("foundation/03-combat/mentor-no-keyword-near-miss", 0),
        ("foundation/03-combat/mentor-no-legal-target", 0),
        ("foundation/03-combat/mentor-nonattacker-rejected", 1),
        ("foundation/03-combat/mentor-self-rejected", 1),
    ]);
}

#[test]
fn mentor_resolution_rechecks_and_instances_agree_through_recipient_boundaries() {
    compare(&[
        ("foundation/03-combat/mentor-multiple-instances", 0),
        ("foundation/03-combat/mentor-negative-power", 0),
        ("foundation/03-combat/mentor-rechecks-after-counter", 0),
        ("foundation/03-combat/mentor-reminder-text", 0),
        ("foundation/03-combat/mentor-source-leaves", 0),
        ("foundation/03-combat/mentor-source-shrinks", 0),
        ("foundation/03-combat/mentor-target-grows", 0),
        ("foundation/03-combat/mentor-target-leaves", 0),
    ]);
}

#[test]
fn mentor_exemplars_agree_through_native_and_recipient_boundaries() {
    compare(&[
        ("sets/GRN/barging-sergeant", 0),
        ("sets/GRN/blade-instructor", 0),
        ("sets/GRN/hammer-dropper", 0),
        ("sets/GRN/sunhome-stalwart", 0),
    ]);
}

fn compare(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let cases = cases
        .iter()
        .copied()
        .map(|(case, expected)| {
            let source = std::fs::read(root.join(format!("{case}.mtg"))).unwrap();
            let check = std::fs::read_to_string(root.join(format!("{case}.check"))).unwrap();
            (case, source, check, expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let mut failures = Vec::new();
    for (case, source, check, expected) in cases {
        let native = run(&source, case, ExecutionPath::Native);
        let recipient = run(&source, case, ExecutionPath::PlayerView);
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            if result.code != expected {
                failures.push(format!(
                    "{case} {path}: expected {expected}, got {}: {output}",
                    result.code
                ));
            } else if expected == 0 {
                for assertion in check.lines().filter(|line| !line.is_empty()) {
                    if !output.lines().any(|line| line == assertion) {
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
