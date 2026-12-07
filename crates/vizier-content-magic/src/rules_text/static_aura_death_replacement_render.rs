use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::StaticRestriction;

pub(super) fn render(
    restriction: &StaticRestriction,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match restriction {
        StaticRestriction::AuraSacrificeForIndestructible => Ok(vec![RulesTextToken::Text(
            "If enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until end of turn.".to_owned(),
        )]),
        StaticRestriction::EnchantedCreatureWouldDieReturnToHand => Ok(vec![RulesTextToken::Text(
            "If a creature you control that's enchanted would die, return it to its owner's hand instead.".to_owned(),
        )]),
        _ => Err(RulesTextErrorKind::InvalidProgramShape("Aura replacement")),
    }
}
