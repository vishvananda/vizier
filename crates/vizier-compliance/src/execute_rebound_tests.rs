//! Casting an exiled choice may require another choice for X, modes or targets.
use super::*;

macro_rules! source {
    ($slug:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/02-casting/",
            $slug,
            ".mtg"
        ))
    };
}

pub(super) fn rebound_choices_resume_targets_variables_and_decline_without_early_rejection() {
    let compiler = crate::CasePackCompiler::new().unwrap();
    for (source, expected) in [
        (source!("rebound-hand-instant"), CaseCategory::Legal),
        (source!("rebound-hand-sorcery"), CaseCategory::Legal),
        (source!("rebound-declined"), CaseCategory::Legal),
        (source!("rebound-resolves-to-exile"), CaseCategory::Legal),
        (source!("rebound-no-keyword-near-miss"), CaseCategory::Legal),
        (
            source!("rebound-exiled-cast-near-miss"),
            CaseCategory::Legal,
        ),
        (source!("rebound-countered-near-miss"), CaseCategory::Legal),
        (
            source!("rebound-illegal-target-near-miss"),
            CaseCategory::Legal,
        ),
        (
            source!("rebound-too-early-near-miss"),
            CaseCategory::Illegal,
        ),
        (
            source!("rebound-before-trigger-near-miss"),
            CaseCategory::Illegal,
        ),
        (source!("rebound-free-x"), CaseCategory::Legal),
        (source!("rebound-free-x-untargeted"), CaseCategory::Legal),
        (source!("rebound-free-x-near-miss"), CaseCategory::Illegal),
    ] {
        let parsed = parse_input(source, "rebound.mtg").unwrap();
        let id = parsed.header.as_ref().unwrap().case_id.clone();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let result =
            execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{id}: {error:?}"));
        assert_eq!(
            result.report.category, expected,
            "{id}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{id}: premature rejection"
        );
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            if expected == CaseCategory::Legal {
                proto::ActionResult::Committed
            } else {
                proto::ActionResult::Rejected
            },
            "{id}"
        );
    }
}

#[test]
fn rebound_does_not_reschedule_the_graveyard_flashback_cast() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "rebound-graveyard-near-miss-original",
        include_bytes!("testdata/rebound-graveyard-near-miss-original.mtg"),
        include_str!("testdata/rebound-graveyard-near-miss-original.check"),
    )]);
}
