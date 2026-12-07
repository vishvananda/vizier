//! CR 702.120: pay the additional cost once per selected mode beyond the first.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;
use vizier_content_magic::{AdditionalCostDefinition, ModeChoiceDefinition};

pub(super) fn has_cost(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some_and(|choice| choice.escalate.is_some())
}

pub(in crate::game) fn append_costs(
    choice: &ModeChoiceDefinition,
    choices: &StackChoices,
    costs: &mut Vec<AdditionalCostDefinition>,
) {
    if let Some(cost) = &choice.escalate {
        let count = choices.modes.len().saturating_sub(1);
        if let [AdditionalCostDefinition::TapPermanent(predicate)] =
            cost.additional_costs.as_slice()
        {
            if let Ok(count) = u16::try_from(count)
                && count > 0
            {
                costs.push(AdditionalCostDefinition::TapPermanentCount {
                    count,
                    predicate: predicate.clone(),
                });
            }
        } else {
            for _ in 0..count {
                costs.extend_from_slice(&cost.additional_costs);
            }
        }
    }
}

pub(super) fn add_costs(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    options: Vec<crate::cardpack::CostPaymentOption>,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    let Some(choice) = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .filter(|choice| choice.escalate.is_some())
    else {
        return Some(options);
    };
    if choices.modes.is_empty() {
        return Some(options);
    }
    if !super::decision_modes::valid_choice(Some(choice), &choices.modes) {
        return None;
    }
    let cost = choice.escalate.as_ref()?;
    let added = engine
        .pack
        .locked_cost_payment_options(cost.mana_cost, &choices.variables)?;
    Some(crate::cardpack::CostPaymentOption::repeat(
        options,
        &added,
        u32::try_from(choices.modes.len().saturating_sub(1)).ok()?,
    ))
}

#[cfg(test)]
#[path = "escalate_tests.rs"]
pub(crate) mod tests;
