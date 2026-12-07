//! Life-gain bounds shared by spell and ability instruction planning.

use vizier_core::ObjectId;

use super::EngineFault;
use super::mana_permission::mana_kind;
use crate::state::{DamageOutcome, ObjectRole};

/// The life a resolving spell gains from an already-resolved damage result,
/// bounded by each recipient and the mana its own ability restricts.
pub(super) fn bounded_life_gain<'a>(
    query: impl Into<super::query::RulesQuery<'a>>,
    object: ObjectId,
    result: &DamageOutcome,
) -> Result<i64, EngineFault> {
    let query = query.into();
    Ok(resolved_life_gain(result).min(variable_mana_life_gain_bound(query, object)?))
}

pub(super) fn resolved_life_gain(result: &DamageOutcome) -> i64 {
    // Each contribution is bounded by actual damage. The result already proves
    // that the sum of those nonnegative amounts fits in i64.
    result
        .recipients
        .iter()
        .map(|recipient| recipient.amount.min(recipient.bound).max(0))
        .sum()
}

/// The upper bound the resolving object's own ability places on life gained
/// from its damage: the mana of one kind spent on its variable cost. Only a
/// spell pays a variable cost, so every other source gains an unbounded
/// amount, as does a spell whose ability names no such bound.
pub(super) fn variable_mana_life_gain_bound<'a>(
    query: impl Into<super::query::RulesQuery<'a>>,
    object: ObjectId,
) -> Result<i64, EngineFault> {
    let query = query.into();
    let Some(ObjectRole::Spell(spell)) = query.object(object).map(|state| &state.role) else {
        return Ok(i64::MAX);
    };
    let definition = query
        .card_definition(object)
        .ok_or(EngineFault::SpellDefinition)?;
    let Some(spent) = query
        .pack
        .abilities(definition)
        .into_iter()
        .find_map(|ability| ability.variable_mana_life_gain_bound)
    else {
        return Ok(i64::MAX);
    };
    let requirement = u32::try_from(
        query
            .pack
            .variable_mana_requirement_index(definition)
            .ok_or(EngineFault::SpellDefinition)?,
    )
    .map_err(|_| EngineFault::VariableRangeOverflow)?;
    spell
        .payment
        .payments
        .iter()
        .filter(|payment| payment.requirement.0 == requirement && payment.kind == mana_kind(spent))
        .try_fold(0_i64, |total, payment| {
            total
                .checked_add(payment.amount.get())
                .ok_or(EngineFault::LifeOverflow)
        })
}
