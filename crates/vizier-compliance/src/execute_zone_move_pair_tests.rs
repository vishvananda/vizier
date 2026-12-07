use crate::{
    CaseCategory, build_fixture, compile_fixture_pack, elaborate_input, execute_fixture,
    parse_input,
};
use vizier_magic::state::{MagicEventKind, RegionScope, ZoneKind};

fn run(source: &str, expected: CaseCategory) -> crate::ExecutedFixture {
    let parsed = parse_input(source, "fixed-target-return.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let result =
        execute_fixture(build_fixture(&input, pack).expect("fixture"), &input).expect("execute");
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    if expected == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    }
    result
}

pub(super) fn fixed_target_return_requires_two_distinct_targets() {
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/05-effects/fixed-target-return-owner-hand-duplicates.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/fixed-target-return-owner-hand-missing.mtg"
        ),
    ] {
        run(source, CaseCategory::Illegal);
    }
}

pub(super) fn fixed_target_return_moves_simultaneously_and_keeps_a_surviving_target() {
    let result = run(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/fixed-target-return-owner-hand.mtg"
        ),
        CaseCategory::Legal,
    );
    assert!(result.fixture.engine.batches().iter().flat_map(|batch| &batch.events)
        .any(|event| matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.len() == 2)));
    let result = run(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/fixed-target-return-owner-hand-partial.mtg"
        ),
        CaseCategory::Legal,
    );
    let engine = &result.fixture.engine;
    let a = result.fixture.players["A"];
    let b = result.fixture.players["B"];
    for (kind, player) in [(ZoneKind::Hand, a), (ZoneKind::Graveyard, b)] {
        let region = engine
            .state()
            .active_instance()
            .regions
            .iter()
            .find_map(|(_, region)| {
                (region.kind == kind && region.scope == RegionScope::Player(player))
                    .then_some(region)
            })
            .expect("player region");
        assert_eq!(region.loose_objects.len(), 1);
    }
}
