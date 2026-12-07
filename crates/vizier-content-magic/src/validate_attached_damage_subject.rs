//! Attachment damage subjects have explicit event and recipient domains.
use crate::{AbilityDefinition, AbilityTrait, TriggerDefinition};
pub(super) fn valid(ability: &AbilityDefinition, trigger: &TriggerDefinition) -> Option<bool> {
    if matches!(
        trigger.subject,
        crate::TriggerSubject::AttachedCombatDamageRecipient
            | crate::TriggerSubject::DamagedAttachedObject
    ) {
        return Some(
            trigger.event == crate::TriggerEventKind::Damage
                && trigger.additional_events.is_empty()
                && trigger.controller_scope == crate::TriggerControllerScope::Any
                && ability.traits.contains(&AbilityTrait::UsesAttachedObject)
                && if trigger.subject == crate::TriggerSubject::AttachedCombatDamageRecipient {
                    trigger.object_filter == Some(crate::TargetPredicate::Player)
                } else {
                    trigger.object_filter.is_none()
                },
        );
    }
    None
}
