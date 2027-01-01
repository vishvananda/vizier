//! Decode damage restriction operands and their permanent-origin qualifier.

use super::{
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
    StaticRestrictionError,
};

/// Added to the condition operand when the source type or subtype must belong to a permanent.
pub const PERMANENT_DAMAGE_SOURCE_BIT: i64 = 8;
pub const UNBLOCKED_CREATURE_DAMAGE_SOURCE: i64 = -4;
/// Added to the card type operand when the spell must have the chosen color.
pub const CHOSEN_COLOR_SPELL_BIT: u8 = 4;

pub(super) fn qualify_damage_source(
    source: StaticDamageSource,
    condition: i64,
) -> Result<(StaticDamageSource, StaticDamageCondition), StaticRestrictionError> {
    if condition & PERMANENT_DAMAGE_SOURCE_BIT == 0 {
        return Ok((source, decode_damage_condition(condition)?));
    }
    let qualified = match source {
        StaticDamageSource::PermanentTypes(types) => StaticDamageSource::BattlefieldTypes(types),
        StaticDamageSource::Subtype(subtype) => StaticDamageSource::BattlefieldSubtype(subtype),
        _ => return Err(StaticRestrictionError),
    };
    Ok((
        qualified,
        decode_damage_condition(condition & !PERMANENT_DAMAGE_SOURCE_BIT)?,
    ))
}

pub(super) fn decode_damage_recipient(
    value: i64,
) -> Result<StaticDamageRecipient, StaticRestrictionError> {
    match value {
        1 => Ok(StaticDamageRecipient::Source),
        2 => Ok(StaticDamageRecipient::SourceAndCreaturesBandedWithSource),
        3 => Ok(StaticDamageRecipient::Controller),
        4 => Ok(StaticDamageRecipient::AttachedObject),
        5 => Ok(StaticDamageRecipient::All),
        6 => Ok(StaticDamageRecipient::AttachedObjectAndSource),
        7 => Ok(StaticDamageRecipient::ControllerCreatures),
        8 => Ok(StaticDamageRecipient::ControllerAndOtherPermanents),
        _ => Err(StaticRestrictionError),
    }
}

pub(super) fn decode_damage_condition(
    value: i64,
) -> Result<StaticDamageCondition, StaticRestrictionError> {
    match value {
        1 => Ok(StaticDamageCondition::Always),
        2 => Ok(StaticDamageCondition::SourceAttacking),
        3 => Ok(StaticDamageCondition::SourceUntapped),
        4 => Ok(StaticDamageCondition::CombatOnly),
        5 => Ok(StaticDamageCondition::AttachedObjectNotEnchantment),
        6 => Ok(StaticDamageCondition::SourceUntappedCombat),
        _ => Err(StaticRestrictionError),
    }
}

pub(super) fn decode_damage_outcome(
    outcome: i64,
    value: i64,
) -> Result<StaticDamageOutcome, StaticRestrictionError> {
    match (outcome, value) {
        (1, 0) => Ok(StaticDamageOutcome::Prevent),
        (2, 0) => Ok(StaticDamageOutcome::RedirectToSource),
        (3, minimum) if minimum > 0 => Ok(StaticDamageOutcome::ControllerLifeFloor { minimum }),
        (4, 0) => Ok(StaticDamageOutcome::RedirectToAttachedObject),
        (5, 0) => Ok(StaticDamageOutcome::RedirectToAttachedObjectController),
        (6, 0) => Ok(StaticDamageOutcome::RedirectToSourceController),
        (7, 0) => Ok(StaticDamageOutcome::AsInfect),
        _ => Err(StaticRestrictionError),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infect_result_needs_a_player_recipient_and_no_operand() {
        let outcome = decode_damage_outcome(7, 0).unwrap();
        assert_eq!(outcome, StaticDamageOutcome::AsInfect);
        assert!(decode_damage_outcome(7, 1).is_err());
        assert!(decode_damage_outcome(255, 0).is_err());
        let admits = |recipient| {
            super::super::damage_validation::allows(
                &StaticDamageSource::Any,
                recipient,
                StaticDamageCondition::Always,
                outcome,
            )
        };
        assert!(admits(StaticDamageRecipient::Controller));
        assert!(!admits(StaticDamageRecipient::Source));
        assert!(!admits(StaticDamageRecipient::All));
    }

    #[test]
    fn controller_creatures_is_a_known_recipient_and_unknown_is_rejected() {
        assert_eq!(
            decode_damage_recipient(7),
            Ok(StaticDamageRecipient::ControllerCreatures)
        );
        assert!(decode_damage_recipient(9).is_err());
    }
}
