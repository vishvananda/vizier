//! Mandatory selected-mode costs compose with the ordinary spell payment owner.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;

pub(super) fn has_cost(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some_and(|choice| !choice.spree_costs.is_empty())
}

pub(super) fn can_pay_unannounced(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let Some(choice) = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
    else {
        return false;
    };
    choice.modes.iter().any(|mode| {
        let mut selected = choices.clone();
        selected.modes = vec![crate::state::ModeId(mode.ordinal)];
        super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject_with_choices(subject, &selected),
        ) && engine.subject_can_pay(player, subject, &selected)
    })
}

pub(super) fn add_costs(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    mut options: Vec<crate::cardpack::CostPaymentOption>,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    let Some(choice) = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .filter(|choice| !choice.spree_costs.is_empty())
    else {
        return Some(options);
    };
    if !super::decision_modes::valid_choice(Some(choice), &choices.modes) {
        return None;
    }
    for mode in &choice.modes {
        if choices
            .modes
            .iter()
            .any(|selected| selected.0 == mode.ordinal)
        {
            let index = usize::try_from(mode.ordinal.checked_sub(1)?).ok()?;
            let cost = *choice.spree_costs.get(index)?;
            let added = engine
                .pack
                .locked_cost_payment_options(cost, &choices.variables)?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
    }
    Some(options)
}

#[cfg(test)]
#[path = "spree_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "spree_free_cast_tests.rs"]
pub(crate) mod free_cast_tests;
