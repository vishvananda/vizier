//! Decoding of a static `ChangeSpell` rule: what the rules let each spell of
//! the named players do while its source applies it (rules 601.3b and 611.3).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{Operation, Program, SpellFrequency, ValueType, history_predicate};

use crate::{StaticRestriction, StaticRestrictionError};

/// The static spell rule that a program states. `None` is a program without
/// this operation. An error is a malformed program with it.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::ChangeSpell {
            inputs,
            next: Some(next),
            changes,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let standing = next.standing?;
    if next.this_turn
        || changes.is_empty()
        || !changes
            .iter()
            .all(|change| change.stands() && change.is_positive())
        || !crate::static_cost_filtered::source_bound(program, constants.len(), inputs)
        || !next
            .predicate
            .as_ref()
            .map_or(constants.is_empty(), |predicate| {
                crate::granted_spell_predicate_is_supported(predicate, changes)
            })
        || standing.frequency == SpellFrequency::FirstEachTurn
            && !next.predicate.as_ref().is_none_or(history_predicate)
    {
        return Some(Err(StaticRestrictionError));
    }
    let words = constants
        .iter()
        .zip(inputs)
        .map(|(constant, input)| {
            if let Operation::ConstSubtype { out, value } = constant
                && out == input
                && out.value_type == ValueType::Subtype
                && !value.is_empty()
            {
                Some(value.clone())
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>();
    Some(
        words
            .map(|words| StaticRestriction::SpellRule {
                rule: standing,
                changes: changes.clone(),
                predicate: next.predicate.clone(),
                words,
            })
            .ok_or(StaticRestrictionError),
    )
}
