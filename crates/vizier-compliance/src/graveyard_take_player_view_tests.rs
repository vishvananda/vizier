//! Top graveyard selection agrees in native and independently reconstructed views.
use crate::ExecutionPath;
#[test]
fn graveyard_top_selection_agrees_through_player_view() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "graveyard-take-top.mtg",
            include_bytes!("testdata/graveyard-take-top.mtg"),
            include_str!("testdata/graveyard-take-top.check"),
        ),
        (
            "graveyard-take-empty.mtg",
            include_bytes!("testdata/graveyard-take-empty.mtg"),
            include_str!("testdata/graveyard-take-empty.check"),
        ),
    ];
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"b526962e-be8a-4803-b038-57869bb96751","name":"Soldevi Digger","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{2}: Put the top card of your graveyard on the bottom of your library."}"#).unwrap();
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle]).unwrap();
    for (name, source, expected) in cases {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(recipient.code, native.code, "{name}");
        assert_eq!(recipient.output, native.output, "{name}");
        let output = String::from_utf8_lossy(&native.output);
        for fact in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
    }
}
