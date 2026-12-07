//! Execute the shared-rule proofs through the adapter's real choice transitions.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

pub(crate) fn hand_discard_hosts_and_chained_choices_survive_checkpoints() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Cerebral Confiscation",
        "Crimson Kobolds",
        "Forest",
        "Great Furnace",
        "Grief",
        "Mistform Stalker",
        "Pilfering Imp",
        "The Torment of Gollum",
        "Urza's Bauble",
    ])
    .unwrap();
    for (name, source, category) in [
        (
            "activated",
            include_str!(
                "../../../compliance/cases/foundation/05-effects/revealed-nonland-discard-activated.mtg"
            ),
            CaseCategory::Legal,
        ),
        (
            "amass-existing",
            include_str!(
                "../../../compliance/cases/foundation/05-effects/revealed-nonland-discard-amass-existing.mtg"
            ),
            CaseCategory::Legal,
        ),
        (
            "modal",
            include_str!(
                "../../../compliance/cases/foundation/05-effects/revealed-nonland-discard-modal.mtg"
            ),
            CaseCategory::Legal,
        ),
        (
            "rejects-land",
            include_str!("testdata/revealed-nonland-discard-rejects-land.mtg"),
            CaseCategory::Illegal,
        ),
        (
            "triggered",
            include_str!(
                "../../../compliance/cases/foundation/05-effects/revealed-nonland-discard-triggered.mtg"
            ),
            CaseCategory::Legal,
        ),
    ] {
        let parsed = parse_input(source, name).unwrap();
        let pack = compiler
            .compile_fixture_with_candidates(&parsed, &[])
            .unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            executed.report.category, category,
            "{name}: {:?}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{name}"
        );
    }
}
