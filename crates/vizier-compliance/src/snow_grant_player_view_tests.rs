//! Snow grants and expiry agree through recipient execution.
use crate::ExecutionPath;

#[test]
fn snow_grant_agrees_through_player_view() {
    let cases: [(&str, &[u8], &str); 3] = [
        (
            "snow-grant-active.mtg",
            include_bytes!("testdata/snow-grant-active.mtg"),
            include_str!("testdata/snow-grant-active.check"),
        ),
        (
            "snow-grant-expired.mtg",
            include_bytes!("testdata/snow-grant-expired.mtg"),
            include_str!("testdata/snow-grant-expired.check"),
        ),
        (
            "snow-grant-modal.mtg",
            include_bytes!("testdata/snow-grant-modal.mtg"),
            include_str!("testdata/snow-grant-modal.check"),
        ),
    ];
    let modal: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb53","name":"Modal Snow Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Target permanent becomes snow until end of turn.\n• Draw a card."}"#).unwrap();
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb51","name":"Snow Grant Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target permanent becomes snow until end of turn."}"#).unwrap();
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle, modal])
            .unwrap();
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

#[test]
fn modal_snow_grant_and_removal_round_trip_through_both_recipients() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "snow-roundtrip-modal-grant.mtg",
            include_bytes!("testdata/snow-roundtrip-modal-grant.mtg"),
            include_str!("testdata/snow-roundtrip-modal-grant.check"),
        ),
        (
            "snow-roundtrip-modal.mtg",
            include_bytes!("testdata/snow-roundtrip-modal.mtg"),
            include_str!("testdata/snow-roundtrip-modal.check"),
        ),
    ];
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb55","name":"Snow Roundtrip Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Target permanent becomes snow until end of turn.\n• Target permanent isn't snow until end of turn."}"#).unwrap();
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
        for fact in expected.lines() {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
    }
}
