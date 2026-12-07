//! Recipient impact: typed casting election, return-cost snapshot and entry
//! provenance. Native and `PlayerView` execution check the same positive and
//! negative fixtures, including the issued mode/payment actions and both
//! recipients' serialized views. Local roots and replay are also covered in
//! `game::web_slinging::tests`; unified integration admission is unverified.

#[test]
fn foundation_payments_and_refusals_agree_through_player_view() {
    let oracle = include_str!("../../../fixtures/cards/web-slinging-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    crate::player_view_retained_cost_tests::compare_cases_with_oracle(
        &[
            ("foundation/02-casting/web-slinging-colored", 0),
            ("foundation/02-casting/web-slinging-generic-colored", 0),
            ("foundation/02-casting/web-slinging-returns-to-owner", 0),
            ("foundation/02-casting/web-slinging-rejects-untapped", 1),
            ("foundation/02-casting/web-slinging-rejects-opponent", 1),
            ("foundation/02-casting/web-slinging-rejects-noncreature", 1),
            ("foundation/02-casting/web-slinging-requires-colored", 1),
            ("foundation/02-casting/web-slinging-entry-paid", 0),
            ("foundation/02-casting/web-slinging-entry-ordinary", 0),
        ],
        &oracle,
    );

    let source = include_bytes!("testdata/web-slinging-zero-cost-rejects-untapped.mtg");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let refused = run(source, "web-slinging-zero-cost-rejects-untapped.mtg", path);
        assert_eq!(refused.code, 1, "{path:?}: {:?}", refused.output);
    }
}

pub(crate) fn exemplars_agree_through_player_view() {
    let cases = [
        (
            "SPM/spider-man-web-slinger",
            include_str!("../../../compliance/cases/sets/SPM/spider-man-web-slinger.mtg"),
        ),
        (
            "MSC/amazing-spider-girl",
            include_str!("../../../compliance/cases/sets/MSC/amazing-spider-girl.mtg"),
        ),
        (
            "SPM/spiders-man-heroic-horde",
            include_str!("../../../compliance/cases/sets/SPM/spiders-man-heroic-horde.mtg"),
        ),
    ];
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/web-slinging-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (name, source) in cases {
        let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
    }
}
