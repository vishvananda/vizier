//! An ability in exile returns its exact source through both command paths.
use crate::ExecutionPath;

#[test]
fn source_in_exile_resolves_through_both_paths() {
    let source = include_bytes!("testdata/source-zone-exile.mtg");
    let expected = include_str!("testdata/source-zone-exile.check");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca70","name":"Exile Witness","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Mutant","power":"2","toughness":"1","oracle_text":"{0}: Put this card from exile onto the battlefield tapped. Activate only as a sorcery."}"#).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[oracle]).unwrap();
    let native = run(source, "source-zone-exile.mtg", ExecutionPath::Native);
    let recipient = run(source, "source-zone-exile.mtg", ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        native.code,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);
    let output = String::from_utf8_lossy(&native.output);
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}
