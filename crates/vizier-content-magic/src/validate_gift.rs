//! Validate the typed opponent capture carried by a permanent gift delivery.
pub(super) fn valid_capture(trigger: &crate::TriggerDefinition) -> bool {
    trigger.captures == [crate::TriggerCapture::GiftRecipient]
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
        && trigger.intervening_condition
            == Some(crate::TriggerConditionDefinition::SourceGiftPromised)
}
