use crate::{
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerCapture, TriggerEventKind,
    TriggerSubject,
};

pub(super) fn valid(
    event: TriggerEventKind,
    subject: TriggerSubject,
    activation_cost_filter: TriggerActivationCostFilter,
    activation_kind_filter: TriggerActivationKindFilter,
    captures: &[TriggerCapture],
    is_mana_ability: bool,
    uses_attached_object: bool,
) -> bool {
    event == TriggerEventKind::AbilityActivated
        && subject == TriggerSubject::AttachedObject
        && (is_mana_ability
            || (uses_attached_object
                && activation_cost_filter == TriggerActivationCostFilter::TapsSource
                && activation_kind_filter == TriggerActivationKindFilter::NonMana
                && captures == [TriggerCapture::ActivatedStackAbility]))
}
