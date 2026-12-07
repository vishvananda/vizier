use crate::ExecutionPath;
pub(super) fn payment_counts_agree(
    compare: fn(&str),
    run: fn(&[u8], &str, ExecutionPath) -> crate::AdapterResult,
) {
    for name in ["colored-repeat", "generic-once", "generic-repeat", "unpaid"] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/multikicker-{name}.mtg"
        ));
    }
    // The no-keyword case is hypothetical and was retained as private
    // testdata when the public corpus moved to printed card identities.
    let name = "multikicker-missing-keyword";
    let source = include_bytes!("testdata/multikicker-missing-keyword.mtg");
    let native = run(source, name, ExecutionPath::Native);
    let recipient = run(source, name, ExecutionPath::PlayerView);
    assert_eq!(native.code, 0, "native {name}: {:?}", native.output);
    assert_eq!(
        recipient.code, 0,
        "recipient {name}: {:?}",
        recipient.output
    );
    assert_eq!(native.output, recipient.output, "observation {name}");
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/multikicker-missing-keyword.check")
        .lines()
        .filter(|line| !line.is_empty())
    {
        assert!(
            observation.lines().any(|line| line == fact),
            "missing {fact}"
        );
    }
    for name in ["insufficient-mana", "ordinary-kicker-once"] {
        let relative = format!("compliance/cases/foundation/02-casting/multikicker-{name}.mtg");
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let source = std::fs::read(root.join(&relative)).unwrap();
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            1,
            "native {relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            1,
            "recipient {relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        // Recipient payment admission can refuse an impossible payment before
        // native AutoPay reports cannot_pay. Both are legal-action refusals;
        // an unsupported view or engine fault uses a different result code.
        if name == "insufficient-mana" {
            assert_eq!(native.output, b"cannot_pay");
            assert!(String::from_utf8_lossy(&recipient.output).contains("truncated=false"));
        }
    }
}
