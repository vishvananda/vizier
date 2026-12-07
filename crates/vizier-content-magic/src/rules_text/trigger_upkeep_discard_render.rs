//! Render the upkeep discard-or-sacrifice contract from typed metadata and IR.

use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerStep,
    TriggerSubject,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("upkeep discard-or-sacrifice");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
        || payment.cost != (ResolutionPaymentCost::DiscardCards { count: 1 })
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let [source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget { target, .. },
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Target
        || target != source
        || inputs.as_slice() != [*source]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "At the beginning of your upkeep, sacrifice this creature unless you discard a card."
            .to_owned(),
    )])
}
