//! Temporary attack requirements agree through independent recipients.
use crate::ExecutionPath;

#[test]
fn targeted_attack_requirement_and_expiry_agree_through_player_view() {
    let cases: [(&str, &[u8], bool); 4] = [
        (
            "temp-attack-required.mtg",
            include_bytes!("testdata/temp-attack-required.mtg"),
            true,
        ),
        (
            "temp-attack-omitted.mtg",
            include_bytes!("testdata/temp-attack-omitted.mtg"),
            false,
        ),
        (
            "temp-attack-defender.mtg",
            include_bytes!("testdata/temp-attack-defender.mtg"),
            true,
        ),
        (
            "temp-attack-expired.mtg",
            include_bytes!("testdata/temp-attack-expired.mtg"),
            true,
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb81","name":"Attack Requirement Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature attacks this turn if able."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb82","name":"Required Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":""}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb83","name":"Other Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb84","name":"Defender Witness","layout":"normal","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender","keywords":["Defender"]}"#,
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
            let output = String::from_utf8_lossy(&native.output);
            assert!(output.lines().any(|line| line == "legal;"));
            assert!(
                output
                    .lines()
                    .any(|line| line == "$spell.zone = A.graveyard;")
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
