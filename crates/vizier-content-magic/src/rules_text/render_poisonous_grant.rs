//! Poisonous is a granted combat-damage trigger, never a toxic contribution.
use crate::rules_text::fragments::TokenBuilder;
use crate::rules_text::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, CounterKind, DefinitionCatalog,
    SourceTapCondition, StaticContribution, StaticControllerScope, StaticObjectRelation,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    contribution: &StaticContribution,
    granted: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if contribution.condition.is_some()
        || !crate::rules_text::static_selected_render::exact_creature_selector(
            catalog,
            &contribution.selector,
            StaticControllerScope::Any,
            StaticObjectRelation::AttachedToSource,
        )
    {
        return Ok(None);
    }
    let Some(amount) = poisonous_amount(catalog, granted) else {
        return Ok(None);
    };
    let mut output = TokenBuilder::default();
    output.extend(
        crate::rules_text::static_render::static_subject(
            catalog,
            Some(&contribution.selector),
            true,
        )?
        .0,
    );
    output.text(format!(" has poisonous {amount}."));
    Ok(Some(output.finish()))
}

fn poisonous_amount(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<u32> {
    let trigger = ability.trigger.as_ref()?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || ability.mode_choice.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: counter,
            value: counter_value,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || counter.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || input != player
        || *counter_value != CounterKind::Poison.runtime_tag()
        || inputs.as_slice() != [*target, *counter, *amount]
    {
        return None;
    }
    u32::try_from(*value).ok()
}
