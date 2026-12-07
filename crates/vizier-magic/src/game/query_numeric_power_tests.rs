use std::collections::BTreeMap;

use super::matches;
use crate::game::test_support::{BEARS, CARDS, change_power, setup_two_bears};
use crate::state::{GameInt, VariableId};
use vizier_content_magic::{
    NumberExpr, NumberVariable, TargetComparison, TargetNumericComparison, TargetNumericValue,
    TargetObjectRole,
};
use vizier_core::MatchId;

pub(in crate::game) fn power_target_bounds_use_current_power_and_chosen_x() {
    let (mut engine, _, _, object, _) = setup_two_bears(MatchId(*b"power-target-q__"));
    let types = engine
        .rules_query()
        .current_characteristics(object)
        .expect("characteristics")
        .type_line
        .card_types
        .into_vec();
    let mut bound = TargetNumericComparison {
        role: TargetObjectRole::Permanent,
        required_types: types,
        value: TargetNumericValue::Power,
        comparison: TargetComparison::GreaterThanOrEqual,
        operand: NumberExpr::Constant(2),
    };
    assert!(matches(engine.rules_query(), object, &bound, None));
    bound.operand = NumberExpr::Constant(3);
    assert!(!matches(engine.rules_query(), object, &bound, None));
    change_power(&mut engine, object, 1);
    assert!(matches(engine.rules_query(), object, &bound, None));
    bound.comparison = TargetComparison::LessThanOrEqual;
    bound.operand = NumberExpr::Variable(NumberVariable::ChosenX);
    let mut variables = BTreeMap::from([(VariableId(0), GameInt::new(2))]);
    // Before an X is selected, enumeration offers type-legal candidates.
    assert!(matches(engine.rules_query(), object, &bound, None));
    assert!(!matches(
        engine.rules_query(),
        object,
        &bound,
        Some(&variables)
    ));
    variables.insert(VariableId(0), GameInt::new(3));
    assert!(matches(
        engine.rules_query(),
        object,
        &bound,
        Some(&variables)
    ));
    change_power(&mut engine, object, -4);
    variables.insert(VariableId(0), GameInt::ZERO);
    assert!(matches(
        engine.rules_query(),
        object,
        &bound,
        Some(&variables)
    ));
}

pub(in crate::game) fn power_numeric_target_rejects_noncreatures() {
    use crate::game::test_support::{FOREST, setup_two_creatures};
    let (engine, _, _, creature, land) =
        setup_two_creatures(MatchId(*b"power-target-n__"), CARDS, BEARS, FOREST);
    let required_types = engine
        .rules_query()
        .current_characteristics(creature)
        .expect("creature")
        .type_line
        .card_types
        .into_vec();
    let bound = TargetNumericComparison {
        role: TargetObjectRole::Permanent,
        required_types,
        value: TargetNumericValue::Power,
        comparison: TargetComparison::LessThanOrEqual,
        operand: NumberExpr::Variable(NumberVariable::ChosenX),
    };
    assert!(!matches(engine.rules_query(), land, &bound, None));
    assert!(!matches(
        engine.rules_query(),
        land,
        &bound,
        Some(&BTreeMap::from([(VariableId(0), GameInt::new(100))]))
    ));
}

#[test]
fn target_counter_bound_rechecks_current_counter_and_kind() {
    let (mut engine, _, _, object, _) = setup_two_bears(MatchId(*b"counter-target__"));
    let types = engine
        .rules_query()
        .current_characteristics(object)
        .unwrap()
        .type_line
        .card_types
        .into_vec();
    let bound = TargetNumericComparison {
        role: TargetObjectRole::Permanent,
        required_types: types,
        value: TargetNumericValue::Counter(vizier_content_magic::CounterKind::PlusOnePlusOne),
        comparison: TargetComparison::GreaterThanOrEqual,
        operand: NumberExpr::Constant(1),
    };
    assert!(!matches(engine.rules_query(), object, &bound, None));
    let kind =
        crate::game::source_counter::kind_id(vizier_content_magic::CounterKind::PlusOnePlusOne);
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .counters
        .insert(kind, GameInt::new(1));
    assert!(matches(engine.rules_query(), object, &bound, None));
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .counters
        .remove(&kind);
    assert!(!matches(engine.rules_query(), object, &bound, None));
}
