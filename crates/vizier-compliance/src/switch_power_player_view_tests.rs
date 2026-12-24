//! Layer 7d remains observable through the recipient projection.
use crate::ExecutionPath;

#[test]
fn switches_counters_modifiers_and_expiration_agree_through_player_view() {
    let cases: [(&str, &[u8], &str); 3] = [
        (
            "switch-pump.mtg",
            include_bytes!("testdata/switch-pump.mtg"),
            include_str!("testdata/switch-pump.check"),
        ),
        (
            "switch-twice.mtg",
            include_bytes!("testdata/switch-twice.mtg"),
            include_str!("testdata/switch-twice.check"),
        ),
        (
            "switch-expired.mtg",
            include_bytes!("testdata/switch-expired.mtg"),
            include_str!("testdata/switch-expired.check"),
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca71","name":"Switch Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca72","name":"Pump Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +2/+0 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca73","name":"Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}"#,
        ),
    ];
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
        for fact in expected.lines() {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
    }
}
