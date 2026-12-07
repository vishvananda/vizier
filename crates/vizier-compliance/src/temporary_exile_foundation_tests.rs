//! Positive and negative temporary moves through both command boundaries.
//! The tagged view path checks both recipients, wire round trips, independent
//! roots and issued commands at every action and suspension boundary.
use crate::ExecutionPath;

#[test]
fn mixed_artifact_planeswalker_keeps_exact_temporary_exile_checks() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "temporary exile of an artifact planeswalker",
        include_bytes!("testdata/temporary-exile-type-unions-original.mtg"),
        include_str!("testdata/temporary-exile-type-unions-original.check"),
    )]);
}

#[test]
fn temporary_exile_targets_and_departures_agree_through_both_boundaries() {
    let slugs = &[
        "source-left-before-resolution",
        "new-source-incarnation",
        "return-owner",
        "other-source-left",
        "controller-revalidated",
        "nonland-types",
        "controller-near-miss",
        "land-near-miss",
        "type-union",
        "union-controller-near-miss",
        "union-type-near-miss",
        "controller-near-miss-valid-control",
        "land-near-miss-valid-control",
        "union-controller-near-miss-valid-control",
        "union-type-near-miss-valid-control",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = slugs
        .iter()
        .map(|slug| {
            std::fs::read(root.join(format!(
                "compliance/cases/foundation/temporary-exile/{slug}.mtg"
            )))
            .unwrap()
        })
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    for (slug, source) in slugs.iter().zip(&sources) {
        let check = std::fs::read_to_string(root.join(format!(
            "compliance/cases/foundation/temporary-exile/{slug}.check"
        )))
        .unwrap();
        let native_source = std::str::from_utf8(source)
            .unwrap()
            .replace(", \"boundary:recipient-root-order\"", "");
        let native = execute(native_source.as_bytes(), slug, ExecutionPath::Native);
        let expected = u8::from(check.starts_with("illegal;"));
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, expected, "native {slug}: {output}");
        for line in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "illegal;")
        {
            assert!(
                output.lines().any(|observed| observed == line),
                "{slug}: missing {line}\n{output}"
            );
        }
        let recipient = execute(source, slug, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            expected,
            "recipient {slug}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(recipient.output, native.output, "{slug}");
        }
    }
}
