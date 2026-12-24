//! Render echo from its typed upkeep condition, payment and sacrifice action.

use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerConditionDefinition, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep, TriggerSubject,
};

use super::fragments::{TokenBuilder, mana_cost_tokens};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("echo upkeep payment");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition
            != Some(TriggerConditionDefinition::SourceControlledSincePreviousUpkeep)
        || trigger.condition_program.is_some()
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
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
    let mut output = TokenBuilder::default();
    match &payment.cost {
        ResolutionPaymentCost::Fixed(cost) => {
            output.text("Echo ");
            output.extend(mana_cost_tokens(catalog, *cost)?);
        }
        ResolutionPaymentCost::DiscardCards { count: 1 } => {
            output.text("Echo—Discard a card.");
        }
        ResolutionPaymentCost::MoveSelectedPermanents {
            mandatory: false,
            destination: crate::AbilityZone::Graveyard,
            selection,
            quantity_variable: 0,
            minimum: 2,
            maximum: 2,
            exact_source_counter: None,
        } if selection.card_types
            == [catalog
                .registries
                .card_types
                .id_for("Land")
                .ok_or_else(invalid)?]
            && selection.required_subtypes.is_empty()
            && selection.color.is_none()
            && selection.tapped.is_none()
            && selection.excluded_keywords.is_empty()
            && selection.controller == Some(TriggerPlayer::AbilityController)
            && selection.creator.is_none()
            && selection.object.is_none() =>
        {
            output.text("Echo—Sacrifice two lands.");
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}
