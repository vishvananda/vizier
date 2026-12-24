//! Alternative casting forms lock their cost, targets, and program together.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{ModeId, RuleTag, StackChoices};
use vizier_content_magic::CostExprId;

pub(super) const AWAKEN_CAST: RuleTag = RuleTag(702_113);
pub(super) const CLEAVE_CAST: RuleTag = RuleTag(702_148);

pub(super) fn cost_id(engine: &MagicEngine, subject: InFlightSubject) -> Option<CostExprId> {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return None;
    }
    let choice = engine.ability_for_subject(subject)?.mode_choice.as_ref()?;
    choice
        .cleave
        .as_ref()
        .map(|cleave| cleave.mana_cost)
        .or(choice.overload)
        .or_else(|| choice.awaken.as_ref().map(|awaken| awaken.mana_cost))
}

pub(super) fn selected_cost(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<CostExprId> {
    let modes = if choices.modes.is_empty() {
        stored_choices(engine, subject)
            .map(|choices| choices.modes.as_slice())
            .unwrap_or_default()
    } else {
        choices.modes.as_slice()
    };
    (modes == [ModeId(2)]).then_some(())?;
    cost_id(engine, subject)
}

fn stored_choices(engine: &MagicEngine, subject: InFlightSubject) -> Option<&StackChoices> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != subject {
        return None;
    }
    match &cursor.stage {
        super::in_flight::InFlightStage::Targets { choices, .. }
        | super::in_flight::InFlightStage::Variables { choices, .. }
        | super::in_flight::InFlightStage::Payment(choices) => Some(choices),
        _ => None,
    }
}

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let object = subject.object();
    let Some(owner) = engine.owner(object) else {
        return false;
    };
    !super::cascade::is_free_cast(engine, object)
        && !super::play_grant::free_subject(engine, subject)
        && !super::delayed_free_cast::waives_mana_cost(engine, object, owner)
        && !super::plot::can_cast(engine, owner, object)
        && super::madness::cost_id(engine, object, owner).is_none()
        && super::flashback::cost_id(engine, object, owner).is_none()
        && super::graveyard_power_cast::cost_id(engine, object, owner).is_none()
        && super::mayhem::cost_id(engine, object, owner).is_none()
        && !super::airbend::can_cast(engine, object, owner)
        && super::foretell::cost_id(engine, object, owner).is_none()
}

pub(super) fn valid_variables(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<bool> {
    let cost = selected_cost(engine, subject, choices)?;
    let variable = engine
        .pack
        .catalog()
        .cost(cost)?
        .symbols
        .contains(&vizier_content_magic::ManaSymbol::Variable);
    Some(if variable {
        choices.variables.len() == 1
            && choices
                .variables
                .get(&crate::state::VariableId(0))
                .is_some_and(|value| *value >= vizier_core::CheckedI64::ZERO)
            && engine
                .pack
                .locked_cost_payment_options(cost, &choices.variables)
                .is_some()
    } else {
        choices.variables.is_empty()
    })
}

pub(super) fn variable_range(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: vizier_core::PlayerId,
    choices: &StackChoices,
) -> Result<Option<super::PendingVariable>, super::EngineFault> {
    let mut preview = engine.clone();
    preview
        .in_flight
        .as_mut()
        .ok_or(super::EngineFault::DecisionRouting)?
        .begin_payment(choices.clone())?;
    preview.payable_variable_range(player, subject)
}

pub(super) fn variable_cost(engine: &MagicEngine, subject: InFlightSubject) -> Option<bool> {
    selected_variable_cost(engine, subject, stored_choices(engine, subject)?)
}

pub(super) fn selected_variable_cost(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<bool> {
    let cost = selected_cost(engine, subject, choices)?;
    Some(
        engine
            .pack
            .catalog()
            .cost(cost)?
            .symbols
            .contains(&vizier_content_magic::ManaSymbol::Variable),
    )
}

pub(super) fn provenance(engine: &MagicEngine, subject: InFlightSubject) -> RuleTag {
    let choice = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref());
    if choice.is_some_and(|choice| choice.cleave.is_some()) {
        CLEAVE_CAST
    } else if choice.is_some_and(|choice| choice.awaken.is_some()) {
        AWAKEN_CAST
    } else {
        super::overload::OVERLOAD_CAST
    }
}
