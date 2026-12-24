//! A temporary Defender exception is target-scoped in both recipients.
use crate::ExecutionPath;

#[test]
fn defender_exception_and_other_attack_restrictions_agree_through_player_view() {
    let cases: [(&str, &[u8], bool); 6] = [
        (
            "defender-exception-allowed.mtg",
            include_bytes!("testdata/defender-exception-allowed.mtg"),
            true,
        ),
        (
            "defender-exception-other.mtg",
            include_bytes!("testdata/defender-exception-other.mtg"),
            false,
        ),
        (
            "defender-exception-restricted.mtg",
            include_bytes!("testdata/defender-exception-restricted.mtg"),
            false,
        ),
        (
            "defender-exception-ally.mtg",
            include_bytes!("testdata/defender-exception-ally.mtg"),
            true,
        ),
        (
            "defender-exception-sick.mtg",
            include_bytes!("testdata/defender-exception-sick.mtg"),
            false,
        ),
        (
            "defender-exception-expired.mtg",
            include_bytes!("testdata/defender-exception-expired.mtg"),
            false,
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb91","name":"Defender Exception Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature can attack this turn as though it didn't have defender."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb92","name":"Wall Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender","keywords":["Defender"]}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb93","name":"Other Wall Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender","keywords":["Defender"]}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb94","name":"Restricted Wall Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender\nThis creature can't attack alone.","keywords":["Defender"]}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb95","name":"Ally Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}"#,
        ),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (name, source, legal) in cases {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        if legal {
            assert_eq!(
                native.code,
                0,
                "{name}: {}",
                String::from_utf8_lossy(&native.output)
            );
            assert_eq!(recipient.code, native.code, "{name}");
            assert_eq!(recipient.output, native.output, "{name}");
            assert!(
                String::from_utf8_lossy(&native.output)
                    .lines()
                    .any(|line| line == "legal;")
            );
        } else {
            assert_eq!(native.code, 1, "{name}");
            assert_eq!(native.output, b"illegal_attacker", "{name}");
            assert_eq!(recipient.code, 1, "{name}");
            assert!(
                recipient.output == b"illegal_attacker"
                    || recipient.output.starts_with(
                        b"PlayerView action binding: InvalidAction; intent=Some(DeclareAttackers"
                    ),
                "{name}: {}",
                String::from_utf8_lossy(&recipient.output)
            );
        }
    }
}
