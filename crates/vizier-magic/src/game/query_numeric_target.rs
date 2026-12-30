use std::collections::BTreeMap;

use vizier_content_magic::{
    NumberExpr, NumberVariable, TargetComparison, TargetNumericComparison, TargetNumericValue,
    TargetObjectRole,
};
use vizier_core::ObjectId;

use super::RulesQuery;
use crate::state::{GameInt, ObjectRole, VariableId};

pub(super) fn matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    comparison: &TargetNumericComparison,
    variables: Option<&BTreeMap<VariableId, GameInt>>,
) -> bool {
    let Some(state) = engine.object(object) else {
        return false;
    };
    if !role_matches(&state.role, comparison.role)
        || !engine.current_characteristics(object).is_ok_and(|current| {
            comparison
                .required_types
                .iter()
                .all(|card_type| current.type_line.card_types.contains(card_type))
        })
    {
        return false;
    }
    let empty = BTreeMap::new();
    let expected = evaluate(&comparison.operand, variables.unwrap_or(&empty));
    // Candidate enumeration may precede choosing X. Constant bounds still
    // apply at that stage; variable bounds are checked once choices exist.
    if variables.is_none() && expected.is_none() {
        return true;
    }
    actual_value(engine, object, comparison.value)
        .zip(expected)
        .is_some_and(|(actual, expected)| compare(actual, expected, comparison.comparison))
}

/// Read the exact incarnation supplied by the departure, never the object
/// that arrived in the graveyard. No announced variables belong to a death.
pub(in crate::game) fn death_numeric_matches(
    query: RulesQuery<'_>,
    id: crate::state::LastKnownId,
    comparison: &TargetNumericComparison,
) -> bool {
    let Some(before) = query.last_known(id) else {
        return false;
    };
    let NumberExpr::Constant(expected) = comparison.operand else {
        return false;
    };
    if comparison.role != TargetObjectRole::Permanent
        || !role_matches(&before.object.role, comparison.role)
        || !comparison
            .required_types
            .iter()
            .all(|kind| before.characteristics.type_line.card_types.contains(kind))
    {
        return false;
    }
    let actual = match comparison.value {
        TargetNumericValue::Power => before.characteristics.power,
        TargetNumericValue::Toughness => before.characteristics.toughness,
        TargetNumericValue::ManaValue => {
            query.object_reference_mana_value(&crate::state::ObjectReference::LastKnown(id))
        }
        TargetNumericValue::Counter(kind) => Some(
            before
                .object
                .counters
                .get(&crate::game::source_counter::kind_id(kind))
                .copied()
                .unwrap_or(GameInt::ZERO),
        ),
    };
    actual.is_some_and(|actual| compare(actual, expected.into(), comparison.comparison))
}

fn role_matches(role: &ObjectRole, expected: TargetObjectRole) -> bool {
    matches!(
        (role, expected),
        (ObjectRole::Spell(_), TargetObjectRole::Spell)
            | (ObjectRole::Permanent(_), TargetObjectRole::Permanent)
    )
}

fn actual_value(
    engine: RulesQuery<'_>,
    object: ObjectId,
    value: TargetNumericValue,
) -> Option<GameInt> {
    match value {
        TargetNumericValue::Power => engine.current_characteristics(object).ok()?.power,
        TargetNumericValue::Toughness => engine.current_characteristics(object).ok()?.toughness,
        TargetNumericValue::Counter(kind) => crate::game::source_counter::target_count(
            engine,
            &crate::state::TargetRef::Object(object),
            kind.runtime_tag(),
        )
        .map(GameInt::from),
        TargetNumericValue::ManaValue => {
            let card = engine.object(object)?.representation.card_like()?;
            if card.face.face_down.is_some() {
                return Some(GameInt::ZERO);
            }
            engine.object_reference_mana_value(&crate::state::ObjectReference::Live(object))
        }
    }
}

fn compare(actual: GameInt, expected: GameInt, comparison: TargetComparison) -> bool {
    match comparison {
        TargetComparison::LessThan => actual < expected,
        TargetComparison::LessThanOrEqual => actual <= expected,
        TargetComparison::Equal => actual == expected,
        TargetComparison::GreaterThanOrEqual => actual >= expected,
    }
}

fn evaluate(value: &NumberExpr, variables: &BTreeMap<VariableId, GameInt>) -> Option<GameInt> {
    match value {
        NumberExpr::Constant(value) => Some((*value).into()),
        NumberExpr::Variable(NumberVariable::ChosenX) => variables.get(&VariableId(0)).copied(),
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Extension(
            vizier_content_magic::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | vizier_content_magic::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | vizier_content_magic::NumberQuery::ControlledPermanentColorCount
            | vizier_content_magic::NumberQuery::SelectedManaSymbols { .. }
            | vizier_content_magic::NumberQuery::ControlledBasicLandTypeCount
            | vizier_content_magic::NumberQuery::GraveyardCardTypeCount(_)
            | vizier_content_magic::NumberQuery::TimesKicked(_)
            | vizier_content_magic::NumberQuery::ControllerOpponentsAttackedThisCombat
            | vizier_content_magic::NumberQuery::ControllerAttackingCreatureCount
            | vizier_content_magic::NumberQuery::ControlledColoredCreaturesCount(_)
            | vizier_content_magic::NumberQuery::ControllerHandCardCount
            | vizier_content_magic::NumberQuery::ControllerCommanderColorCount
            | vizier_content_magic::NumberQuery::ControlledCreatureCount
            | vizier_content_magic::NumberQuery::AdditionalCostObjectPower
            | vizier_content_magic::NumberQuery::GrantingObjectCounterCount(_)
            | vizier_content_magic::NumberQuery::SourceCounterCount(_),
        ) => None,
        NumberExpr::Add(left, right) => evaluate(left, variables)?
            .checked_add(evaluate(right, variables)?)
            .ok(),
        NumberExpr::Subtract(left, right) => evaluate(left, variables)?
            .checked_sub(evaluate(right, variables)?)
            .ok(),
    }
}

#[cfg(test)]
#[path = "query_numeric_power_tests.rs"]
pub(super) mod power_tests;
