//! Execute the foundation through the shared movement owner and production replay.
//! Recipient admission remains unverified on this pre-repin lane; these are native proofs.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const CASES: [(&str, &str); 6] = [
    (
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/empty-owner-library.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/empty-owner-library.check"
        ),
    ),
    (
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/departed-target.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/departed-target.check"
        ),
    ),
    (
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/noncreature-near-miss.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/noncreature-near-miss.check"
        ),
    ),
    (
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/opponent-owner.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/opponent-owner.check"
        ),
    ),
    (
        include_str!("../../../compliance/cases/foundation/target-owner-library/stolen-owner.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/target-owner-library/stolen-owner.check"
        ),
    ),
    (
        include_str!("../../../compliance/cases/foundation/target-owner-library/token.mtg"),
        include_str!("../../../compliance/cases/foundation/target-owner-library/token.check"),
    ),
];

pub(crate) fn owner_library_top_placement_revalidates_targets_and_replays() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Griptide",
        "Mobilization",
        "Armored Warhorse",
        "Unsummon",
        "Urza's Bauble",
    ])
    .unwrap();
    for (source, expected) in CASES {
        let parsed = parse_input(source, "target-owner-library.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        assert_eq!(
            result.report.category, category,
            "{source}: {:?}",
            result.report.diagnostic
        );
        if category == CaseCategory::Legal {
            assert!(result.report.replay_checked, "{source}");
        }
        let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for fact in expected.lines().skip(1) {
            assert!(
                output.lines().any(|line| line == fact),
                "missing {fact}: {output}\n{source}"
            );
        }
    }
}

#[test]
fn unprinted_empty_owner_library_activation_agrees_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "unprinted-empty-owner-library-activation",
        include_bytes!("testdata/activated-empty-owner-library-original.mtg"),
        include_str!("testdata/activated-empty-owner-library-original.check"),
    )]);
}
