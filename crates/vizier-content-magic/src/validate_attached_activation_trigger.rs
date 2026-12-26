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
            // A body that reads no object of the event stores none, so the
            // observer only compares the source with the attached permanent.
            || (captures.is_empty()
                && activation_cost_filter != TriggerActivationCostFilter::DoesNotTapSource)
            || (uses_attached_object
                && matches!(
                    activation_cost_filter,
                    TriggerActivationCostFilter::Any | TriggerActivationCostFilter::TapsSource
                )
                && matches!(
                    activation_kind_filter,
                    TriggerActivationKindFilter::NonMana | TriggerActivationKindFilter::Loyalty
                )
                && captures == [TriggerCapture::ActivatedStackAbility]))
}
