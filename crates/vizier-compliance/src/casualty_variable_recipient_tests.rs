//! Variable casualty executes through both recipients' issued handles and wire views.
pub(crate) fn variable_casualty_proofs_agree_through_both_recipients() {
    let names = [
        "chosen",
        "overpay",
        "zero",
        "current-power",
        "unpaid",
        "too-small",
        "opponent",
        "noncreature",
        "copy-loyalty",
        "copy-zero",
    ];
    run_cases(&names);
}

pub(crate) fn variable_loyalty_clauses_agree_through_both_recipients() {
    run_cases(&["loyalty-clauses", "demon-gain"]);
}

fn run_cases(names: &[&str]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = names
        .iter()
        .map(|name| {
            std::fs::read(root.join(format!(
                "compliance/cases/foundation/02-casting/casualty-variable-{name}.mtg"
            )))
            .unwrap()
        })
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for (name, source) in names.iter().zip(&sources) {
        let native = run(source, name, crate::ExecutionPath::Native);
        let rejected = matches!(*name, "too-small" | "opponent" | "noncreature");
        let expected_code = u8::from(rejected);
        assert_eq!(
            native.code,
            expected_code,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            expected_code,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if rejected {
            continue;
        }
        assert_eq!(native.output, recipient.output, "{name}");
        let expected = std::fs::read_to_string(root.join(format!(
            "compliance/cases/foundation/02-casting/casualty-variable-{name}.check"
        )))
        .unwrap();
        let output = String::from_utf8_lossy(&native.output);
        for fact in expected.lines().filter(|fact| !fact.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}: {output}"
            );
        }
    }
}
