use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const WAITING: &str = include_str!("testdata/source-damage-life-gain-waits-original.mtg");

fn observation(source: &str) -> proto::ComplianceObservation {
    let parsed = parse_input(source, "pending-ability.mtg").unwrap();
    let pack = CasePackCompiler::for_named_cards(&[])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    observe(&result, &input).unwrap()
}

pub(super) fn pending_damage_trigger_has_portable_identity() {
    let observed = observation(WAITING);
    let state = observed.state.as_ref().unwrap();
    let stack = &state.stack.as_ref().unwrap().objects_bottom_to_top;
    assert_eq!(stack.len(), 1);
    let ability = state.objects.iter().find(|o| o.alias == stack[0]).unwrap();
    assert_eq!(ability.role(), proto::ObjectRole::StackAbility);
    assert_eq!(ability.controller, "A");
    assert_eq!(
        ability.zone.as_ref().unwrap().kind(),
        proto::ZoneKind::Stack
    );
    let text = serialize_observation(&observed).unwrap();
    assert!(text.contains("A.life = 20;"));
    assert!(text.contains("B.life = 18;"));
    assert!(text.contains("stack.objects = [$created_ability_1];"));
}

pub(super) fn generated_ability_aliases_preserve_fixture_aliases() {
    // Stop with the activated ability pending and reserve the first generated
    // name for the permanent to exercise both ability roles and collisions.
    let source = WAITING
        .replace("$source", "$created_ability_1")
        .replace("  A pass priority;\n  B pass priority;\n", "");
    let observed = observation(&source);
    let state = observed.state.as_ref().unwrap();
    let stack = &state.stack.as_ref().unwrap().objects_bottom_to_top;
    assert_eq!(stack, &["created_ability_2"]);
    let permanent = state
        .objects
        .iter()
        .find(|object| object.alias == "created_ability_1")
        .unwrap();
    assert_eq!(permanent.role(), proto::ObjectRole::Permanent);
    let text = serialize_observation(&observed).unwrap();
    assert!(text.contains("A.life = 20;"));
    assert!(text.contains("B.life = 20;"));
}
