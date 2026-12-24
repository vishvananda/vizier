//! Toughness-based combat damage uses the live characteristic in both recipients.
use crate::ExecutionPath;

#[test]
fn toughness_damage_uses_live_value_in_both_recipients() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "toughness-damage-plain.mtg",
            include_bytes!("testdata/toughness-damage-plain.mtg"),
            "B.life = 13;",
        ),
        (
            "toughness-damage-boost.mtg",
            include_bytes!("testdata/toughness-damage-boost.mtg"),
            "B.life = 11;",
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cba1","name":"Toughness Damage Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":"This creature assigns combat damage equal to its toughness rather than its power."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cba2","name":"Ordinary Damage Witness","layout":"normal","type_line":"Creature — Bear","power":"3","toughness":"1","oracle_text":""}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cba3","name":"Toughness Boost Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +0/+2 until end of turn."}"#,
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
        assert!(
            String::from_utf8_lossy(&native.output).contains(expected),
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
    }
}
