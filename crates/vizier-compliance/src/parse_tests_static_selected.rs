use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::parse_input;

const SELECTED_PERMANENTS: &str = include_str!("testdata/static-selected-permanents-original.mtg");

#[test]
fn selected_permanent_selector_and_effects_remain_typed() {
    crate::mentor_charm_review_tests::mentors_select_color_creature_and_controller_and_include_themselves();
    crate::jump_foundation_tests::conditional_flying_and_its_near_misses_agree_at_both_boundaries();
    let input = parse_input(SELECTED_PERMANENTS, "selected-permanents.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "static_selected_permanent_effects");
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "artifact"
    ));
    assert!(matches!(
        operation.operands[1].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "creature"
    ));
    assert!(operation.operands.iter().any(|operand| matches!(
        operand.kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "aura_attachment"
    )));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");
}

#[test]
fn selected_permanent_effects_are_required_and_closed() {
    for invalid in [
        SELECTED_PERMANENTS.replace("effects cant_be_enchanted preserve_existing", "effects"),
        SELECTED_PERMANENTS.replace(
            "cant_be_enchanted preserve_existing",
            "card_specific_guardian_rule",
        ),
    ] {
        parse_input(&invalid, "invalid-selected-permanents.mtg")
            .expect_err("invalid selected-permanent effect");
    }
}
