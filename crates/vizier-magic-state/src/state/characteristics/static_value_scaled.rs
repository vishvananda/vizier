//! A change of power and toughness by the value of the contribution's count
//! program (rule 613.4c).
//!
//! The program reads the source and its controller and no affected
//! permanent, so it runs once for each source in each state, however many
//! permanents the ability affects. Each run costs at most the program's
//! verified work bound, and each application after it is constant.

use vizier_content_magic::StaticContributionValue;
use vizier_core::{CheckedI64, ObjectId};

use super::super::memo;
use super::{
    CharacteristicError, CharacteristicQuery, CharacteristicRules, CurrentCharacteristics,
    MatchingStaticContribution, PowerToughnessDelta, apply_scaled_delta,
};
use crate::state::MagicState;

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
    delta: PowerToughnessDelta,
    fixed: PowerToughnessDelta,
) -> Result<bool, CharacteristicError> {
    let value = contribution
        .value
        .ok_or(CharacteristicError::UnknownEffectOperation)?;
    let count = counted(query.state, query.rules, contribution.source, value)?;
    apply_scaled_delta(current, delta, CheckedI64::new(count))?;
    apply_scaled_delta(current, fixed, CheckedI64::new(1))?;
    Ok(true)
}

/// The two numbers that the value of a contribution gives: for each axis its
/// factor times the value plus its constant.
pub(in crate::state::characteristics) fn value_of(
    state: &MagicState,
    rules: &CharacteristicRules,
    contribution: &MatchingStaticContribution<'_>,
    axes: [(i64, i64); 2],
) -> Result<(i64, i64), CharacteristicError> {
    let value = contribution
        .value
        .ok_or(CharacteristicError::UnknownEffectOperation)?;
    let value = counted(state, rules, contribution.source, value)?;
    let [power, toughness] = axes.map(|(factor, fixed)| {
        value
            .checked_mul(factor)
            .and_then(|scaled| scaled.checked_add(fixed))
            .ok_or(CharacteristicError::NumericOverflow)
    });
    Ok((power?, toughness?))
}

/// A characteristic-defining power and toughness of `source` (rules 604.3
/// and 613.4a). Each defined axis is its factor times the value plus its
/// constant.
pub(in crate::state::characteristics) fn define(
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    value: StaticContributionValue,
    power: Option<(i64, i64)>,
    toughness: Option<(i64, i64)>,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let value = counted(state, rules, source, value)?;
    let axis = |(factor, fixed): (i64, i64)| {
        value
            .checked_mul(factor)
            .and_then(|scaled| scaled.checked_add(fixed))
            .map(CheckedI64::new)
            .ok_or(CharacteristicError::NumericOverflow)
    };
    if let Some(power) = power {
        current.power = Some(axis(power)?);
    }
    if let Some(toughness) = toughness {
        current.toughness = Some(axis(toughness)?);
    }
    Ok(())
}

pub(in crate::state::characteristics) fn counted(
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    value: StaticContributionValue,
) -> Result<i64, CharacteristicError> {
    let StaticContributionValue { program, register } = value;
    let fresh = || {
        rules
            .rule_host()
            .ok_or(CharacteristicError::ConditionProgram)?
            .guard_count(state, rules, source, program, register)
    };
    // The count reads the board, so the permanent that it changes does too.
    memo::note_board_read();
    if let Some(remembered) = memo::static_value(state, source, program, register) {
        if memo::verifying() {
            memo::check("static count", &remembered, &fresh()?);
        }
        return Ok(remembered);
    }
    let count = fresh()?;
    memo::remember_static_value(state, source, program, register, count);
    Ok(count)
}
