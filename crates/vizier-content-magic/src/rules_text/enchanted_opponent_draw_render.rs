use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{ActionKind, Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("enchanted-opponent draw trigger");
    let trigger = ability.trigger.as_ref().ok_or(error.clone())?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || trigger.event != TriggerEventKind::DrawCard
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
    {
        return Err(error);
    }

    let program = resolution_program(catalog, ability)?;
    if crate::optional_draw_program::count(program) != Some(1) {
        return Err(error);
    }
    let decoder = ProgramDecoder::new(program)?;
    let [player, amount] = decoder.unique_action(ActionKind::MayDrawCards)? else {
        return Err(error);
    };
    let [controller] = program.parameters.as_slice() else {
        return Err(error);
    };
    let [
        Operation::ConstInt {
            out: amount_register,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::MayDrawCards,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(error);
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player != controller
        || inputs.as_slice() != [*player, *amount_register]
        || amount != amount_register
        || decoder.integer(*amount)? != 1
    {
        return Err(error);
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever enchanted opponent draws a card, you may draw a card.");
    Ok(output.finish())
}
