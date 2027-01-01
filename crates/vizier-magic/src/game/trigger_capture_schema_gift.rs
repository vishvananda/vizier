//! Zone-change capture contracts, including the entry payment and gift recipient.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityZone, TriggerConditionDefinition, TriggerDefinition, TriggerSubject,
};

pub(super) fn zone_matches(trigger: &TriggerDefinition, values: &[TypedValue]) -> bool {
    if let Some(measure) = trigger.entry_target_payment() {
        return matches!(values, [TypedValue::Integer(amount)] if amount.get() >= 0
            && (measure != vizier_content_magic::TriggerCapture::SpellColorsSpent
                || amount.get() <= 5));
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::TimesKicked]
        || matches!(
            trigger.captures.as_slice(),
            [vizier_content_magic::TriggerCapture::SquadPayments(_)]
        )
    {
        return trigger.subject == TriggerSubject::Source
            && trigger.to_zone == Some(AbilityZone::Battlefield)
            && trigger.intervening_condition.is_none()
            && matches!(values, [TypedValue::Object(_), TypedValue::Integer(count)] if count.get() >= 0);
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::SourceCastFromHand] {
        return trigger.subject == TriggerSubject::Source
            && trigger.to_zone == Some(AbilityZone::Battlefield)
            && trigger.from_zone.is_none()
            && trigger.intervening_condition.is_none()
            && matches!(values, [TypedValue::Object(_), TypedValue::Player(_), TypedValue::Integer(value)] if matches!(value.get(), 0 | 1));
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::ExploitedBySource] {
        return super::super::exploit::zone_captures_valid(trigger, values);
    }
    if trigger.captures != [vizier_content_magic::TriggerCapture::GiftRecipient] {
        return matches!(values, [TypedValue::Object(_)]);
    }
    trigger.intervening_condition == Some(TriggerConditionDefinition::SourceGiftPromised)
        && trigger.subject == TriggerSubject::Source
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && matches!(values, [TypedValue::Object(_), TypedValue::Player(_)])
}
