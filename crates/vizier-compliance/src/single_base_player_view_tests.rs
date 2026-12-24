//! Independent recipient execution preserves the untouched base axis.
use crate::ExecutionPath;

#[test]
fn single_base_axis_changes_agree_through_player_view() {
    let cases: [(&str, &[u8], &str); 6] = [
        (
            "base-power.mtg",
            include_bytes!("testdata/base-power.mtg"),
            include_str!("testdata/base-power.check"),
        ),
        (
            "base-toughness-only.mtg",
            include_bytes!("testdata/base-toughness-only.mtg"),
            include_str!("testdata/base-toughness-only.check"),
        ),
        (
            "base-toughness.mtg",
            include_bytes!("testdata/base-toughness.mtg"),
            include_str!("testdata/base-toughness.check"),
        ),
        (
            "base-followup.mtg",
            include_bytes!("testdata/base-followup.mtg"),
            include_str!("testdata/base-followup.check"),
        ),
        (
            "base-noncreature.mtg",
            include_bytes!("testdata/base-noncreature.mtg"),
            include_str!("testdata/base-noncreature.check"),
        ),
        (
            "base-expired.mtg",
            include_bytes!("testdata/base-expired.mtg"),
            include_str!("testdata/base-expired.check"),
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb61","name":"Base Power Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature has base power 1 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb62","name":"Base Toughness Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature has base toughness 2 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb63","name":"Pump Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +2/+3 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb64","name":"Switch Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb65","name":"Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"3","toughness":"5","oracle_text":""}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb67","name":"Permanent Base Power Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target permanent has base power 1 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb68","name":"Permanent Base Toughness Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target permanent has base toughness 2 until end of turn."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb69","name":"Artifact Witness","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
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
        if name == "base-noncreature.mtg" {
            assert!(
                !output
                    .lines()
                    .any(|line| line.starts_with("$artifact.power =")
                        || line.starts_with("$artifact.toughness =")),
                "{output}"
            );
        }
        for fact in expected.lines() {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
    }
}
