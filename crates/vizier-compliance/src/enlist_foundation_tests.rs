//! Execute enlist's positive and negative proofs through both command paths.
use crate::ExecutionPath;

pub(crate) fn assert_paired_foundations() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        ("attacker-rejected", 1),
        ("current-power", 0),
        ("decline", 0),
        ("expiration", 0),
        ("haste", 0),
        ("last-known-power", 0),
        ("negative-power", 0),
        ("noncreature-rejected", 1),
        ("opponent-rejected", 1),
        ("pending-trigger", 0),
        ("power", 0),
        ("self-rejected", 1),
        ("sick-rejected", 1),
        ("tapped-rejected", 1),
        ("zero-power", 0),
    ]
    .into_iter()
    .map(|(slug, expected)| {
        let relative = format!("compliance/cases/foundation/enlist/{slug}.mtg");
        let source = std::fs::read_to_string(root.join(&relative)).unwrap();
        (slug, expected, relative, source)
    })
    .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, _, _, source)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources(&sources).expect("enlist fixture compiler");
    for (slug, expected, relative, source) in cases {
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        assert_eq!(
            native.code,
            expected,
            "native {slug}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient_source =
            source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        let recipient = run(
            recipient_source.as_bytes(),
            &relative,
            ExecutionPath::PlayerView,
        );
        assert_eq!(
            recipient.code,
            expected,
            "PlayerView {slug}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(recipient.output, native.output, "observation {slug}");
        }
    }
}

// No card in the pinned Oracle release prints two Enlist instances.
#[test]
fn multiple_enlist_instances_and_reuse_refusal_match_both_recipients() {
    let cases: [(&str, &[u8], &str, u8); 2] = [
        (
            "multiple",
            include_bytes!("testdata/enlist-multiple-instances.mtg"),
            include_str!("testdata/enlist-multiple-instances.check"),
            0,
        ),
        (
            "reuse",
            include_bytes!("testdata/enlist-reuse-rejected.mtg"),
            include_str!("testdata/enlist-reuse-rejected.check"),
            1,
        ),
    ];
    let mut run =
        crate::adapter::fixture_session_for_sources(&cases.map(|(_, source, _, _)| source))
            .unwrap();
    for (name, source, check, code) in cases {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        assert_eq!(native.code, code, "{name}: {:?}", native.output);
        assert_eq!(recipient.code, code, "{name}: {:?}", recipient.output);
        if code == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let output = String::from_utf8(native.output).unwrap();
            for fact in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{name}: missing {fact}\n{output}"
                );
            }
        }
    }
}
