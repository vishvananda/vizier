//! Classify typed entry effects for their replacement program slot.
use crate::{EffectRecipient, EffectSpec, ReplacementEffectSpec};

pub(super) fn is_entry_replacement(effect: &EffectSpec) -> bool {
    if let EffectSpec::ManaColorsSpent { effect } = effect {
        return is_entry_replacement(effect);
    }
    if let EffectSpec::Conditional {
        condition:
            crate::EffectCondition::SpellWasKicked
            | crate::EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn
            | crate::EffectCondition::SourceControllerCelebration
            | crate::EffectCondition::SpellManaSpentAtLeast { .. }
            | crate::EffectCondition::TriggeringSpellManaSpentAtLeast(_)
            | crate::EffectCondition::CreaturesDiedThisTurn
            | crate::EffectCondition::ControllerDistinctCreaturePowersAtLeast(_)
            | crate::EffectCondition::ControllerControlsCreaturePowerAtLeast(_),
        effect,
        otherwise: None,
    } = effect
    {
        return is_entry_replacement(effect);
    }
    matches!(
        effect,
        EffectSpec::StaticEffectDiscardMayTopdeck(crate::StaticRuleEffect::InitializeDayAsEnters)
            | EffectSpec::PrepareObject {
                recipient: EffectRecipient::Source
            }
            | EffectSpec::EntersTapped { .. }
            | EffectSpec::EntersLoseControllerLifeTotal
            | EffectSpec::EntersAsCopy { .. }
            | EffectSpec::EntersChooseValues { .. }
            | EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
                timing: crate::StoredIntegerTiming::Entry,
                ..
            })
            | EffectSpec::LifePaymentOnEntry { .. }
            | EffectSpec::Sunburst
            | EffectSpec::Bloodthirst(_)
            | EffectSpec::EntersWithCounters { .. }
            | EffectSpec::EntersWithVariableCounters { .. }
            | EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::Riot
                    | ReplacementEffectSpec::Tribute { .. }
                    | ReplacementEffectSpec::Amplify { .. }
                    | ReplacementEffectSpec::Devour { .. }
                    | ReplacementEffectSpec::ExileCreatureCardsOnEntry
            )
    )
}
