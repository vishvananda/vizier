pub(crate) fn converted_cast_faces_costs_and_refusals_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/converted-cast-back", 0),
        ("foundation/02-casting/converted-cast-front", 0),
        ("foundation/02-casting/converted-cast-convert-back", 0),
        ("foundation/02-casting/converted-cast-underpaid", 1),
        ("foundation/02-casting/converted-cast-graveyard-denied", 1),
    ]);
}

#[test]
fn hypothetical_converted_cast_costs_agree_through_both_boundaries() {
    let cases: &[(&[u8], &str)] = &[
        (
            include_bytes!("testdata/converted-cast-zero.mtg"),
            include_str!("testdata/converted-cast-zero.check"),
        ),
        (
            include_bytes!("testdata/converted-cast-hybrid.mtg"),
            include_str!("testdata/converted-cast-hybrid.check"),
        ),
        (
            include_bytes!("testdata/converted-cast-variable.mtg"),
            include_str!("testdata/converted-cast-variable.check"),
        ),
    ];
    let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected) in cases {
        let native = run(
            source,
            "hypothetical-converted-cast.mtg",
            crate::ExecutionPath::Native,
        );
        let recipient = run(
            source,
            "hypothetical-converted-cast.mtg",
            crate::ExecutionPath::PlayerView,
        );
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{output}");
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
        for fact in expected.lines().filter(|line| line.contains(" = ")) {
            assert!(
                output.lines().any(|line| line == fact),
                "missing {fact}: {output}"
            );
        }
    }
}

#[test]
fn discarded_land_play_agrees_through_recipient_export_and_binding() {
    crate::kicker_mayhem_packet_review_tests::canonical_cards_agree_at_recipient_boundaries();
    let source = include_bytes!("../../../compliance/cases/foundation/02-casting/mayhem-land.mtg");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let mut outputs = Vec::new();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source, "mayhem-land", path);
        let output = String::from_utf8(result.output).unwrap();
        assert_eq!(result.code, 0, "{path:?}: {output}");
        assert!(
            output
                .lines()
                .any(|line| line == "$subject.zone = battlefield;"),
            "{path:?}: {output}"
        );
        outputs.push(output);
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn copied_permanent_aliases_preserve_token_observations() {
    let cases = [
        (include_bytes!("../../../compliance/cases/foundation/05-effects/storm-permanent-copy-is-token.mtg").as_slice(), "$created_token_2.zone = battlefield;", 0),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/storm-permanent-copy-rejects-nontoken.mtg").as_slice(), "", 1),
        (include_bytes!("../../../compliance/cases/sets/MH3/amphibian-downpour.mtg").as_slice(), "$created_token_1.zone = battlefield;", 0),
    ];
    let sources = cases.iter().map(|(source, ..)| *source).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected, code) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source, "permanent-copy", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, code, "{path:?}: {output}");
            if code == 0 {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{path:?}: {output}"
                );
            } else {
                assert!(
                    !output.contains("unknown object alias"),
                    "{path:?}: {output}"
                );
            }
        }
    }
}
