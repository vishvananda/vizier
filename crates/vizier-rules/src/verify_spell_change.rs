//! The operands of `ChangeSpell`.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use super::{VerificationError, VerificationErrorKind};
use crate::{
    CastOrigin, IntegerComparison, MAXIMUM_SPELL_CHANGES, NextSpell, ObjectNumber, ObjectPredicate,
    ProgramKind, ProhibitedPlayers, Register, SpellAbility, SpellChange, SpellFrequency,
    StandingSpan, StandingSpells, ValueType,
};

/// A resolving effect changes one spell, waits for the next spell of one
/// player, or states a cost rule that lasts for a time, and reads only subtype
/// words to describe the spells. A static rule changes each spell that its
/// description accepts.
pub(super) fn verify(
    program: ProgramKind,
    parameters: &[Register],
    inputs: &[Register],
    next: Option<&NextSpell>,
    changes: &[SpellChange],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let standing = next.and_then(|next| next.standing);
    if next.is_some_and(|rule| {
        rule.origin == Some(CastOrigin::OutsideHand)
            || standing.is_some_and(|limit| limit.origin == Some(CastOrigin::OutsideHand))
                && (!rule.first_cast_trigger(changes) || rule.predicate.is_some())
    }) {
        return Err(arity(
            "outside the caster's hand requires a first cast trigger",
        ));
    }
    let timed = standing.is_some_and(|standing| standing.span != StandingSpan::Static);
    match program {
        ProgramKind::ContinuousContribution if standing.is_some() && !timed => {
            return verify_standing(parameters, inputs, next, changes, registers);
        }
        ProgramKind::Resolution | ProgramKind::TriggerResolution if standing.is_none() || timed => {
        }
        ProgramKind::Resolution
        | ProgramKind::TriggerResolution
        | ProgramKind::ActivatedCost
        | ProgramKind::TriggerCondition
        | ProgramKind::Replacement
        | ProgramKind::ContinuousContribution
        | ProgramKind::StateBasedAction
        | ProgramKind::ProjectionContribution
        | ProgramKind::TriggerEventCondition => {
            return Err(VerificationError::new(
                VerificationErrorKind::RestrictionProgramKindMismatch,
                "ChangeSpell requires a resolving program or a static rule",
            ));
        }
    }
    if changes.contains(&SpellChange::OfferLifeByManaValue)
        && (changes.len() != 1
            || !matches!(
                next,
                Some(NextSpell {
                    this_turn: true,
                    predicate: None,
                    standing: None,
                    origin: None,
                })
            ))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a life alternative applies alone to the next spell this turn",
        ));
    }
    if changes.is_empty()
        || changes.len() > MAXIMUM_SPELL_CHANGES
        || !changes.iter().all(SpellChange::is_positive)
        || (changes
            .iter()
            .any(|change| matches!(change, SpellChange::CantBeCounteredBySpells { .. }))
            && (!timed || next.is_some_and(|rule| rule.origin.is_some())))
        || (next.is_none() && changes.iter().any(SpellChange::needs_a_later_cast))
        || (changes.len() > 1 && changes.iter().any(SpellChange::grants_trigger))
        || (next.is_some()
            && changes
                .iter()
                .any(|change| matches!(change, SpellChange::EntersWithCountersRead { .. })))
        || changes
            .iter()
            .filter(|change| change.reads_number())
            .count()
            > 1
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "ChangeSpell has positive changes, changes a cast only before the spell is cast, and grants a trigger alone",
        ));
    }
    if let Some(standing) = standing
        && !(timed_rule(standing, changes) && next.is_some_and(|next| !next.this_turn))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a resolving spell rule changes what each spell costs or keeps it from being countered",
        ));
    }
    let Some((subject, words, amount)) = crate::spell_change_operands(inputs, changes) else {
        return Err(arity("ChangeSpell reads a player or a spell"));
    };
    let subject = &subject;
    if let Some(amount) = amount {
        super::require_type(amount, ValueType::Int, registers)?;
    }
    for word in words {
        super::require_type(*word, ValueType::Subtype, registers)?;
    }
    if let Some(next) = next {
        super::require_type(*subject, ValueType::Player, registers)?;
        if let Some(predicate) = &next.predicate {
            super::predicate::verify(predicate, words, registers)?;
        } else if !words.is_empty() {
            return Err(arity("a next spell without a predicate reads no words"));
        }
        return Ok(());
    }
    if !words.is_empty() {
        return Err(arity("a changed spell is the only input"));
    }
    let expected = if subject.value_type == ValueType::Object {
        ValueType::Object
    } else {
        ValueType::Target
    };
    super::require_type(*subject, expected, registers)
}

fn verify_standing(
    parameters: &[Register],
    inputs: &[Register],
    next: Option<&NextSpell>,
    changes: &[SpellChange],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let Some(next) = next else {
        return Err(arity("a static spell rule describes its spells"));
    };
    if changes.is_empty()
        || changes.len() > MAXIMUM_SPELL_CHANGES
        || !changes
            .iter()
            .all(|change| change.stands() && change.is_positive())
        || next.this_turn
        || next
            .standing
            .is_some_and(|standing| !limits_are_read(standing, changes))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a static spell rule has positive changes that stand and no turn limit",
        ));
    }
    if inputs
        .iter()
        .any(|input| input.value_type == ValueType::Int)
    {
        return verify_counted_cascade(parameters, inputs, next, changes, registers);
    }
    if matches!(next.predicate, Some(ObjectPredicate::ManaSpentFrom { .. }))
        && !(next.first_paid_cast(changes)
            && parameters.is_empty()
            && matches!(inputs, [word] if word.value_type == ValueType::Subtype))
    {
        return Err(arity("a paid cast trigger reads one source subtype"));
    }
    super::require_words_then_source(inputs, parameters, registers)?;
    if let Some(predicate) = &next.predicate {
        super::predicate::verify(predicate, inputs, registers)?;
    } else if !inputs.is_empty() {
        return Err(arity("a spell rule without a predicate reads nothing"));
    }
    Ok(())
}

/// A standing Cascade grant can compare mana value to one computed input.
/// The content admission owner verifies the read-only prefix and its meaning.
fn verify_counted_cascade(
    parameters: &[Register],
    inputs: &[Register],
    next: &NextSpell,
    changes: &[SpellChange],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let [source, controller] = parameters else {
        return Err(arity(
            "a counted spell rule binds its source and controller",
        ));
    };
    let [bound] = inputs else {
        return Err(arity("a counted spell rule reads exactly one bound"));
    };
    if source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || parameters
            .iter()
            .any(|parameter| parameter.index == bound.index)
        || next.origin.is_some()
        || next.standing
            != Some(StandingSpells {
                players: ProhibitedPlayers::Controller,
                frequency: SpellFrequency::Every,
                origin: Some(CastOrigin::Hand),
                span: StandingSpan::Static,
            })
        || changes != [SpellChange::GrantAbility(SpellAbility::Cascade)]
        || next.predicate
            != Some(ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::LessThanOrEqual,
                input: 0,
            })
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "unsupported counted standing spell rule",
        ));
    }
    super::require_type(*source, ValueType::Object, registers)?;
    super::require_type(*controller, ValueType::Player, registers)?;
    super::predicate::verify(
        next.predicate.as_ref().expect("checked predicate"),
        inputs,
        registers,
    )
}

/// Whether the engine reads this rule that a resolution states: what each
/// cast spell costs, a trigger that each cast spell gains, or that the
/// described spells can't be countered. A rule
/// about each spell that a player controls only keeps them from a counter.
fn timed_rule(standing: StandingSpells, changes: &[SpellChange]) -> bool {
    if let [SpellChange::CantBeCounteredBySpells { .. }] = changes {
        return standing.frequency == SpellFrequency::EveryControlled
            && standing.players == ProhibitedPlayers::Controller
            && standing.origin.is_none();
    }
    let read = changes.iter().all(|change| {
        matches!(
            change,
            SpellChange::ReduceGeneric(_)
                | SpellChange::IncreaseGeneric(_)
                | SpellChange::ReduceGenericRead
                | SpellChange::CantBeCountered
                | SpellChange::AsThoughFlash
                | SpellChange::GrantAbility(SpellAbility::Cascade | SpellAbility::Storm)
        )
    });
    // A permission to cast does not read the zone of the spell.
    let zone = standing.origin.is_none() || !changes.contains(&SpellChange::AsThoughFlash);
    let frequency = match standing.frequency {
        SpellFrequency::Every => true,
        SpellFrequency::EveryControlled => {
            matches!(changes, [SpellChange::CantBeCountered]) && standing.origin.is_none()
        }
        SpellFrequency::FirstEachTurn => false,
    };
    let named = !matches!(
        standing.players,
        ProhibitedPlayers::EnchantedPlayer
            | ProhibitedPlayers::DefendingPlayer
            | ProhibitedPlayers::NotActive
    );
    read && zone && frequency && named
}

/// The engine counts the spells of a turn only before a spell is cast, so a
/// rule about the first one changes only the permission, the cost or the
/// payment. Its permission to cast does not read the zone of the spell.
fn limits_are_read(standing: StandingSpells, changes: &[SpellChange]) -> bool {
    standing.frequency != SpellFrequency::EveryControlled
        && (standing.frequency == SpellFrequency::Every
            || changes.iter().all(SpellChange::applies_as_cast))
        && (standing.origin.is_none() || !changes.contains(&SpellChange::AsThoughFlash))
}

fn arity(message: &'static str) -> VerificationError {
    VerificationError::new(VerificationErrorKind::ArityMismatch, message)
}

#[cfg(test)]
#[path = "verify_spell_change_tests.rs"]
mod tests;
