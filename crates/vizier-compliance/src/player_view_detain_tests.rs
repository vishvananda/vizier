//! Paired native/issued-recipient detain execution, with independent roots at every action.
use crate::ExecutionPath;

#[test]
fn detain_restrictions_agree_through_player_view() {
    compare([
        ("foundation/detain/activation", 1),
        ("foundation/detain/attack", 1),
        ("foundation/detain/block", 1),
        ("foundation/detain/mana-activation", 1),
        ("foundation/detain/nonland", 1),
    ]);
}

#[test]
fn detain_targets_and_expiry_agree_through_player_view() {
    compare([
        ("foundation/detain/expiry", 0),
        ("foundation/detain/one", 0),
        ("foundation/detain/pair", 0),
    ]);
}

#[test]
fn detain_exemplars_agree_through_player_view() {
    compare([
        ("sets/RTR/azorius-arrester", 0),
        ("sets/RTR/inaction-injunction", 0),
        ("sets/RTR/martial-law", 0),
        ("sets/DGM/lyev-decree", 0),
    ]);
}

fn compare<const N: usize>(cases: [(&str, u8); N]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases.map(|(case, expected)| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read_to_string(root.join(&relative)).unwrap();
        let audited = source.replace(
            "\"detain\"",
            "\"detain\", \"boundary:recipient-root-order\"",
        );
        assert_ne!(source, audited);
        (relative, source, audited, expected)
    });
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let mut failures = Vec::new();
    for (relative, source, audited, expected) in cases {
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        let recipient = run(audited.as_bytes(), &relative, ExecutionPath::PlayerView);
        if native.code != expected
            || recipient.code != expected
            || (expected == 0 && native.output != recipient.output)
        {
            failures.push(format!(
                "{relative}: expected {expected}; native {}: {}; recipient {}: {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
