//! Energy elections use existing recipient decisions, wire graphs and payment roots.
pub(crate) fn energy_foundations_and_exemplar_agree_through_both_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/replicate-energy-paid", 0),
        ("foundation/02-casting/replicate-energy-unaffordable", 1),
        (
            "foundation/02-casting/replicate-energy-zero-and-near-miss",
            0,
        ),
    ]);
}

pub(crate) fn energy_elections_payment_and_copies_survive_independent_recipient_roots() {
    crate::player_view_replicate_tests::assert_instance_elections_and_copies(
        include_str!("testdata/replicate-energy-independent-instances.mtg"),
        32,
    );
}

pub(crate) fn exemplar_agrees_with_oracle_through_both_views() {
    let source = include_bytes!("../../../compliance/cases/sets/MH3/reiterating-bolt.mtg");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../../fixtures/cards/replicate-energy.jsonl"
    ))
    .unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[oracle]).unwrap();
    let native = run(source, "reiterating-bolt.mtg", crate::ExecutionPath::Native);
    let recipient = run(
        source,
        "reiterating-bolt.mtg",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);
}

#[test]
fn unprinted_energy_replicate_elections_match_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "replicate-energy-independent-instances",
            include_bytes!("testdata/replicate-energy-independent-instances.mtg"),
            include_str!("testdata/replicate-energy-independent-instances.check"),
        ),
        (
            "replicate-energy-shared-budget",
            include_bytes!("testdata/replicate-energy-shared-budget.mtg"),
            include_str!("testdata/replicate-energy-shared-budget.check"),
        ),
        (
            "replicate-energy-variants",
            include_bytes!("testdata/replicate-energy-variants.mtg"),
            include_str!("testdata/replicate-energy-variants.check"),
        ),
    ]);
}
