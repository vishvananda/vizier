//! Recipient impact: exact source/ability markers compose existing public scheduled
//! effects and zone-change projections. Execute every boundary through both
//! recipients, wire view round trips, independent roots and issued continuations.
use crate::ExecutionPath;

fn paired(names: &[&str]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/linked-target-exile"
    ));
    let cases = names
        .iter()
        .map(|name| {
            let source = std::fs::read_to_string(root.join(format!("{name}.mtg"))).unwrap();
            let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
            let audited = source.replace(
                "\"linked-exile\"",
                "\"linked-exile\", \"boundary:recipient-root-order\"",
            );
            (name, source, audited, check)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, audited, check) in cases {
        let native = run(source.as_bytes(), name, ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(audited.as_bytes(), name, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
        let output = String::from_utf8(native.output).unwrap();
        for assertion in check.lines().filter(|s| !s.is_empty() && *s != "legal;") {
            assert!(
                output.lines().any(|line| line == assertion),
                "{name}: missing {assertion}: {output}"
            );
        }
    }
}

pub(crate) fn owner_land_and_creature_bounce_agree_through_both_recipients() {
    paired(&["owner-land", "creature-bounce"]);
}

pub(crate) fn artifact_and_unrelated_exile_agree_through_both_recipients() {
    paired(&["artifact", "unrelated-exile"]);
}

pub(crate) fn separate_sources_and_reentry_agree_through_both_recipients() {
    paired(&["separate-sources", "reentry"]);
}

pub(crate) fn separate_trigger_timing_agrees_through_both_recipients() {
    paired(&["return-trigger-pending", "entry-after-leave"]);
}
