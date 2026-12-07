use crate::{build_fixture, compile_fixture_pack, elaborate_input, parse_input};
use vizier_magic::state::{ObjectReference, ObjectRole, ZoneKind};

pub(super) fn discarded_source_stack_alias_keeps_last_known_identity() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/channel-cost-before-resolution.mtg"
    ));
    let parsed = parse_input(source, "channel-cost-before-resolution.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = super::execute_fixture(fixture, &input).expect("execute");
    assert_eq!(executed.report.category, super::CaseCategory::Legal);
    let state = executed.fixture.engine.state();
    let (_, ability) = state
        .objects()
        .iter()
        .find(|(_, object)| object.provenance.lineage == executed.lineages["channel"])
        .expect("aliased stack ability");
    let ObjectRole::StackAbility(ability) = &ability.role else {
        panic!("stack ability role");
    };
    assert!(matches!(ability.source, ObjectReference::LastKnown(_)));
    let (_, subject) = state
        .objects()
        .iter()
        .find(|(_, object)| object.provenance.lineage == executed.lineages["subject"])
        .expect("discarded source");
    assert_eq!(
        state
            .root_instance()
            .regions
            .get(subject.location.region)
            .expect("source region")
            .kind,
        ZoneKind::Graveyard
    );
}
