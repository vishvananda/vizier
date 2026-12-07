//! Escalate's cost applies only to an ordinary distinct-mode spell.
use crate::{AbilityKind, ModeChoiceDefinition};
pub(super) fn invalid(kind: AbilityKind, choice: &ModeChoiceDefinition) -> bool {
    choice.escalate.as_ref().is_some_and(|cost| {
        kind != AbilityKind::Spell
            || choice.minimum != 1
            || usize::from(choice.maximum) != choice.modes.len()
            || choice.modes.len() < 2
            || choice.allow_repetition
            || choice.commander_both
            || choice.entwine.is_some()
            || choice.awaken.is_some()
            || choice.cleave.is_some()
            || choice.overload.is_some()
            || !choice.spree_costs.is_empty()
            || (!cost.additional_costs.is_empty()
                && !matches!(
                    cost.additional_costs.as_slice(),
                    [crate::AdditionalCostDefinition::TapPermanent(_)
                        | crate::AdditionalCostDefinition::DiscardChosenCard]
                ))
    })
}
