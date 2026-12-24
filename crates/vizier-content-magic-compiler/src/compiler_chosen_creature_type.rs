//! Creature-type replacement is a scalar choice followed by a layer-four effect.
use crate::EffectRecipient;
use crate::ability_spec::{ChosenValueUse, ValueChoiceSpec};
use vizier_rules::ScalarChoiceKind;

pub(super) fn choice() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::CreatureType,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::SetSourceCreatureType,
        optional: false,
    }
}

pub(crate) fn attached_choice() -> ValueChoiceSpec {
    ValueChoiceSpec {
        use_value: ChosenValueUse::SetAttachedCreatureType,
        ..choice()
    }
}

#[cfg(test)]
#[path = "compiler_chosen_creature_type_tests.rs"]
pub(crate) mod tests;
