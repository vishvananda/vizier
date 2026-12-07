//! Battalion's declaration condition agrees at both recipient boundaries.
use crate::{AdapterResult, ExecutionPath};

pub(crate) fn assert_paired_foundations(
    run: &mut dyn FnMut(&[u8], &str, ExecutionPath) -> AdapterResult,
) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for (slug, expected) in [
        ("block-restriction-expires", 0),
        ("companion-leaves-after-declaration", 0),
        ("damage-creature", 0),
        ("four-attackers", 0),
        ("only-chosen-target-restricted", 0),
        ("pump", 0),
        ("pump-expiry", 0),
        ("source-not-attacking-near-miss", 0),
        ("target-cannot-block", 1),
        ("three-attackers", 0),
        ("two-attackers-near-miss", 0),
    ] {
        let relative = format!("compliance/cases/foundation/03-combat/battalion-{slug}.mtg");
        let source = std::fs::read_to_string(root.join(&relative)).unwrap();
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        assert_eq!(
            native.code,
            expected,
            "native {slug}: {}",
            String::from_utf8_lossy(&native.output)
        );
        // Force independent root construction in both discovery orders while
        // the adapter round-trips each view and issued recipient command.
        let recipient_source =
            source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        assert_ne!(recipient_source, source);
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
        } else {
            assert_eq!(native.output, b"illegal_blocker");
            assert!(recipient.output.starts_with(
                b"PlayerView action binding: InvalidAction; intent=Some(DeclareBlockers"
            ));
        }
    }
}
