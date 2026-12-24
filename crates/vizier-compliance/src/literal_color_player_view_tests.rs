//! Fixed color replacement is public and consistent through recipient roots.
use crate::ExecutionPath;

#[test]
fn literal_color_replacement_agrees_through_player_view() {
    let cases: [(&str, &[u8], &str); 3] = [
        (
            "literal-color-blue.mtg",
            include_bytes!("testdata/literal-color-blue.mtg"),
            include_str!("testdata/literal-color-blue.check"),
        ),
        (
            "literal-color-timestamp.mtg",
            include_bytes!("testdata/literal-color-timestamp.mtg"),
            include_str!("testdata/literal-color-timestamp.check"),
        ),
        (
            "literal-color-shift.mtg",
            include_bytes!("testdata/literal-color-shift.mtg"),
            include_str!("testdata/literal-color-shift.check"),
        ),
    ];
    let oracle = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb31","name":"Blue Color Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb32","name":"Red Color Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature becomes red until end of turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb33","name":"Two Color Witness","layout":"normal","mana_cost":"{R}{G}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}"#,
    ].into_iter().map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap()).collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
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
