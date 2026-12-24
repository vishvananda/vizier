//! Exiling each library top agrees in native and recipient execution.
use crate::ExecutionPath;

#[test]
fn hidden_library_tops_agree_through_player_view() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "library-tops-both.mtg",
            include_bytes!("testdata/library-tops-both.mtg"),
            include_str!("testdata/library-tops-both.check"),
        ),
        (
            "library-tops-empty.mtg",
            include_bytes!("testdata/library-tops-empty.mtg"),
            include_str!("testdata/library-tops-empty.check"),
        ),
    ];
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb21","name":"Library Tops Witness","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Exile the top card of each player's library."}"#).unwrap();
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
