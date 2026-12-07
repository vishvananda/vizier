//! Paired execution covers the cast observation, optional continuation and exact cost.
use crate::ExecutionPath;
fn paired(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let cases = cases
        .iter()
        .map(|(name, expected)| {
            (
                name,
                *expected,
                std::fs::read(root.join(format!("{name}.mtg"))).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, _, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let mut failures = Vec::new();
    for (name, expected, source) in &cases {
        let native_source = String::from_utf8(source.clone())
            .unwrap()
            .replace("boundary:recipient-root-order", "proof:native");
        let native = run(native_source.as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            if result.code != *expected {
                failures.push(format!(
                    "{name}: {path} expected {expected}, got {}: {}",
                    result.code,
                    String::from_utf8_lossy(&result.output)
                ));
            }
        }
        if *expected == 0 && native.code == 0 && recipient.code == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
pub(crate) fn subtype_casts_and_optional_counter_choices_agree_through_recipient_views() {
    paired(&[
        ("foundation/ki-counters/spirit", 0),
        ("foundation/ki-counters/arcane", 0),
        ("foundation/ki-counters/declined", 0),
        ("foundation/ki-counters/nonmatching", 0),
        ("foundation/ki-counters/controller", 0),
        ("foundation/ki-counters/opponent", 0),
    ]);
}
pub(crate) fn numeric_counter_costs_and_target_counts_agree_through_recipient_views() {
    paired(&[
        ("foundation/ki-counters/tap-two", 0),
        ("foundation/ki-counters/tap-zero", 0),
        ("foundation/ki-counters/insufficient", 1),
        ("foundation/ki-counters/wrong-target-count", 1),
    ]);
}

pub(crate) fn combined_source_cast_and_counter_payment_agree_through_recipient_views() {
    paired(&[("foundation/ki-counters/cast-source", 0)]);
}
