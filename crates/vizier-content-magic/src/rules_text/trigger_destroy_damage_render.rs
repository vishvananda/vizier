use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    ResolutionPaymentCost, ResolutionPaymentOutcome, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep, TriggerSubject,
};

use super::fragments::{TokenBuilder, mana_cost_tokens, object_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::trigger_dynamic_render::resolution_program;
use crate::NumberExpr;

pub(super) fn render_upkeep_destroy_then_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep trigger"))?;
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep payment"))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed upkeep payment",
        ));
    };
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || !ability.targets.is_empty()
        || ability.activation.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller destroy upkeep payment",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy upkeep parameters",
        ));
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec,
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ApplyAction {
            kind: ActionKind::DamageControllerWhenSourceDestroyed,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy upkeep resolution",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || target != source
        || *target_spec != vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
        || inputs.as_slice() != [*source, *controller, *regeneration, *amount]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy upkeep operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, destroy ");
    output.extend(object_subject(catalog, face, false));
    output.text(" unless you pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". If ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is destroyed this way, it deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(*value),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to you.");
    Ok(output.finish())
}

pub(super) fn render_last_counter_removed_attached_damage(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "last-counter trigger",
        ))?;
    let TriggerEventKind::LastCounterRemoved(counter) = trigger.event else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "last-counter removal event",
        ));
    };
    if !unqualified_attachment_axes(ability)
        || ability.kind != AbilityKind::Triggered
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_object_choice.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "last-counter attached destruction trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "last-counter attached destruction resolution",
        ))?;
    let value = crate::attached_destroy_damage_program::decode(program, false).ok_or(
        RulesTextErrorKind::InvalidProgramShape("last-counter attached destruction and damage"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("When the last ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" is removed from this Aura, destroy enchanted land and this Aura deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that land's controller.");
    Ok(output.finish())
}

/// These renderers describe an unconditional instruction with no extra choices.
pub(super) fn unqualified_attachment_axes(ability: &AbilityDefinition) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && !ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability.activation.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
        && ability.mode_choice.is_none()
        && ability.targets.is_empty()
        && ability.additional_costs.is_empty()
        && ability.resolution_objects.is_empty()
        && ability.resolution_mana_spend_restrictions.is_empty()
}
