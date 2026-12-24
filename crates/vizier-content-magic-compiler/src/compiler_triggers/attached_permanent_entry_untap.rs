#[cfg(test)]
use crate::{AbilityAst, EffectRecipient, EffectSpec, TriggerConditionSpec};

#[cfg(test)]
pub(crate) fn untap_attached_if_tapped() -> (AbilityAst, &'static str, &'static str) {
    (
        super::source_entry_trigger_ast(
            Some(TriggerConditionSpec::AttachedObjectIsTapped),
            None,
            vec![EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::AttachedObject,
            }],
        ),
        "trigger.source_enters_conditional_untap_attached_permanent",
        "trigger.attached_object_tapped_entry_untap",
    )
}

#[cfg(test)]
pub(super) use tests::assert_contract;

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn assert_contract() {
        untaps_a_tapped_attached_permanent_when_aura_enters();
    }

    fn untaps_a_tapped_attached_permanent_when_aura_enters() {
        let (ast, _, _) = untap_attached_if_tapped();
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.intervening_condition == Some(TriggerConditionSpec::AttachedObjectIsTapped)
                    && matches!(effects.as_slice(), [EffectSpec::SetTapped {
                        tapped: false,
                        recipient: EffectRecipient::AttachedObject,
                    }])
        ));
    }
}
