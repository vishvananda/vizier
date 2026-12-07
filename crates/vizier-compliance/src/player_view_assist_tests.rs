//! Assist uses the same recipient payment bindings as ordinary casting.
#[test]
fn assist_elections_and_contributions_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/04-mana/assist-full", 0),
        ("foundation/04-mana/assist-partial", 0),
        ("foundation/04-mana/assist-declined", 0),
        ("foundation/04-mana/assist-chosen-x", 0),
        ("foundation/04-mana/assist-sources", 0),
        ("foundation/04-mana/assist-sacrificed-sources", 0),
        ("foundation/04-mana/assist-overpayment", 1),
        ("foundation/04-mana/assist-self-near-miss", 1),
        ("foundation/04-mana/assist-colored-near-miss", 1),
        ("foundation/04-mana/assist-near-miss", 1),
    ]);
}

#[test]
fn assist_recipient_roots_preserve_private_hands() {
    let source = include_str!("../../../compliance/cases/foundation/04-mana/assist-full.mtg")
        .replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        .replace("state {", "state {\n  card \"Forest\" as $private_a { owner = A; controller = A; zone = A.hand; }\n  card \"Island\" as $private_b { owner = B; controller = B; zone = B.hand; }");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let result = run(
        source.as_bytes(),
        "assist-recipient-roots",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
}
