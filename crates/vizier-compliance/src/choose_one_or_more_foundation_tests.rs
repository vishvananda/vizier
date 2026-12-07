//! The same foundation observations hold across native and recipient execution.
use crate::ExecutionPath;

fn exercise(root: &std::path::Path, slugs: &[&str]) {
    let cases = slugs
        .iter()
        .map(|slug| {
            let stem = format!("choose-one-or-more-{slug}");
            (
                stem.clone(),
                std::fs::read(root.join(format!("{stem}.mtg"))).unwrap(),
                std::fs::read_to_string(root.join(format!("{stem}.check"))).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        // The root-audit tag forces recipient execution even on the native
        // adapter path. Remove only that probe for the independent reference.
        let root_probe = ", \"boundary:recipient-root-order\"";
        let text = std::str::from_utf8(&source).unwrap();
        assert!(text.contains(root_probe), "{name}: missing root audit");
        let native_source = text.replace(root_probe, "");
        let native = run(native_source.as_bytes(), &name, ExecutionPath::Native);
        let recipient = run(&source, &name, ExecutionPath::PlayerView);
        let expected = u8::from(check.starts_with("illegal;"));
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            let output = std::str::from_utf8(&result.output).unwrap();
            assert_eq!(result.code, expected, "{name} {path}: {output}");
            if expected == 0 {
                for assertion in check.lines().filter(|line| !line.is_empty()) {
                    assert!(
                        output.lines().any(|line| line == assertion),
                        "{name} {path}: missing {assertion}\n{output}"
                    );
                }
            }
        }
        if expected == 0 {
            assert_eq!(recipient.output, native.output, "{name}");
        }
    }
}

#[test]
fn modal_choices_and_resolution_agree_through_both_boundaries() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    exercise(
        &root.join("../../compliance/cases/foundation/05-effects"),
        &[
            "first",
            "second",
            "third",
            "first-second",
            "first-third",
            "second-third",
            "first-second-third",
            "spell-target-lost",
            "printed-order",
            "targetless",
            "reject-empty",
            "reject-repeat",
            "reject-unknown",
            "reject-wrong-target",
            "choose-one-near-miss",
        ],
    );
    exercise(
        &root.join("src/testdata"),
        &["activated-target-lost", "fourth-targetless"],
    );
}
