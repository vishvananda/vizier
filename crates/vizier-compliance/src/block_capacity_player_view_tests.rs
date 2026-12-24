//! The source's typed capacity is enforced in both combat recipients.
use crate::ExecutionPath;

#[test]
fn additional_block_capacity_and_exclusions_agree_through_player_view() {
    let cases: [(&str, &[u8], bool); 4] = [
        (
            "capacity-two.mtg",
            include_bytes!("testdata/capacity-two.mtg"),
            true,
        ),
        (
            "capacity-excess.mtg",
            include_bytes!("testdata/capacity-excess.mtg"),
            false,
        ),
        (
            "capacity-other.mtg",
            include_bytes!("testdata/capacity-other.mtg"),
            false,
        ),
        (
            "capacity-flying.mtg",
            include_bytes!("testdata/capacity-flying.mtg"),
            false,
        ),
    ];
    let parse = |text| serde_json::from_str::<vizier_content_magic::CardSource>(text).unwrap();
    let oracle = [
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb71","name":"Block Capacity Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":"This creature can block an additional creature each combat."}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb72","name":"Ground Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"5","oracle_text":""}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb73","name":"Flying Witness","layout":"normal","type_line":"Creature — Bird","power":"1","toughness":"5","oracle_text":"Flying","keywords":["Flying"]}"#,
        ),
        parse(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb75","name":"Ordinary Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":""}"#,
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
            assert_eq!(native.output, b"illegal_blocker", "{name}");
            assert_eq!(recipient.code, 1, "{name}");
            assert!(
                recipient.output == b"illegal_blocker"
                    || recipient.output.starts_with(
                        b"PlayerView action binding: InvalidAction; intent=Some(DeclareBlockers"
                    ),
                "{name}: {}",
                String::from_utf8_lossy(&recipient.output)
            );
        }
    }
}
