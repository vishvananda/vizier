//! Conservative comparison of independently linked counter-payment triggers.

use crate::{AbilityDefinition, DefinitionCatalog, ResolutionPaymentCost};

/// Compare executable definitions without treating their owner or table IDs as
/// rules text. Only the counter-payment trigger contract is admitted here;
/// other forms need their own comparison before they can use this guard.
#[must_use]
pub fn equivalent_counter_payment_trigger(
    catalog: &DefinitionCatalog,
    left: &AbilityDefinition,
    right: &AbilityDefinition,
) -> bool {
    if left.kind != crate::AbilityKind::Triggered || right.kind != crate::AbilityKind::Triggered {
        return false;
    }
    let (Some(left_trigger), Some(right_trigger)) = (&left.trigger, &right.trigger) else {
        return false;
    };
    if left_trigger.condition_program.is_some() || right_trigger.condition_program.is_some() {
        return false;
    }
    let (Some(left_payment), Some(right_payment)) =
        (&left.resolution_payment, &right.resolution_payment)
    else {
        return false;
    };
    let (
        ResolutionPaymentCost::PerSourceCounter {
            cost: left_cost,
            counter: left_counter,
        },
        ResolutionPaymentCost::PerSourceCounter {
            cost: right_cost,
            counter: right_counter,
        },
    ) = (&left_payment.cost, &right_payment.cost)
    else {
        return false;
    };
    if left_counter != right_counter
        || catalog.cost(*left_cost).is_none()
        || catalog.cost(*left_cost) != catalog.cost(*right_cost)
        || left_payment.preparation_program.is_some()
        || right_payment.preparation_program.is_some()
        || left_payment.alternate_program.is_some()
        || right_payment.alternate_program.is_some()
        || left.link.is_some()
        || right.link.is_some()
        || left.programs.condition.is_some()
        || right.programs.condition.is_some()
        || left.programs.cost.is_some()
        || right.programs.cost.is_some()
        || left.programs.replacement.is_some()
        || right.programs.replacement.is_some()
        || left.programs.event_body.is_some()
        || right.programs.event_body.is_some()
        || !left.programs.continuous.is_empty()
        || !right.programs.continuous.is_empty()
    {
        return false;
    }
    let (Some(left_program), Some(right_program)) =
        (left.programs.resolution, right.programs.resolution)
    else {
        return false;
    };
    if catalog.program(left_program).is_none()
        || catalog.program(left_program) != catalog.program(right_program)
    {
        return false;
    }
    let mut normalized = (*left).clone();
    normalized.id = right.id;
    normalized.owner = right.owner;
    normalized.ordinal = right.ordinal;
    normalized.display.clone_from(&right.display);
    normalized.programs.resolution = Some(right_program);
    if let Some(payment) = normalized.resolution_payment.as_mut()
        && let ResolutionPaymentCost::PerSourceCounter { cost, .. } = &mut payment.cost
    {
        *cost = *right_cost;
    }
    normalized == *right
}
