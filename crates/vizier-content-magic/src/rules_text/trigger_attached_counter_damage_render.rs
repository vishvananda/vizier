//! Render attached-object triggers whose damage reads counters on the Aura.

use std::collections::BTreeSet;
use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, CounterKind, DefinitionCatalog,
    PermanentType, SourceTapCondition, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject, ZoneChangeReasonFilter,
};

use super::{RulesTextErrorKind, RulesTextToken, resolution_program, trigger};
use crate::rules_text::fragments::{TokenBuilder, object_subject, target_phrase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match mechanic {
        "trigger.attached_controller_upkeep_source_counter_damage" => {
            render_upkeep_counter_damage(catalog, face, ability)
        }
        "trigger.attached_death_source_counter_damage_target" => {
            render_death_counter_damage(catalog, face, ability)
        }
        "trigger.attached_death_source_damage_controller" => {
            render_death_fixed_damage(catalog, face, ability)
        }
        _ => Err(RulesTextErrorKind::UnsupportedMechanic),
    }
}

fn render_upkeep_counter_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached-upkeep counter damage");
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !ability.targets.is_empty()
        || !has_plain_resolution(ability)
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(invalid());
    }
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: counter_register,
            value: counter_tag,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ResolvingSourceCounterCount,
            inputs: counter_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let counter = counter_from_tag(*counter_tag)?;
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || counter_inputs.as_slice() != [*counter_register]
        || damage_inputs.as_slice() != [*player, *amount]
        || program.required_capabilities
            != BTreeSet::from([Capability::StateQuery, Capability::DamageProposal])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the upkeep of enchanted creature's controller, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals X damage to that player, where X is the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn render_death_counter_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached-death counter damage");
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !has_plain_resolution(ability)
        || !attached_creature_death(catalog, trigger)
    {
        return Err(invalid());
    }
    let [target_group] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target_group.predicate != TargetPredicate::Any {
        return Err(invalid());
    }
    let [target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: counter_register,
            value: counter_tag,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ResolvingSourceCounterCount,
            inputs: counter_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let counter = counter_from_tag(*counter_tag)?;
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || validated_target != target
        || counter_inputs.as_slice() != [*counter_register]
        || damage_inputs.as_slice() != [*target, *amount]
        || program.required_capabilities
            != BTreeSet::from([
                Capability::TargetValidation,
                Capability::StateQuery,
                Capability::DamageProposal,
            ])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When enchanted creature dies, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals X damage to ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(", where X is the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn render_death_fixed_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached-death fixed damage");
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !ability.targets.is_empty()
        || !has_plain_resolution(ability)
        || !attached_creature_death(catalog, trigger)
    {
        return Err(invalid());
    }
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs: controller_inputs,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || subject.value_type != ValueType::Object
        || controller_inputs.as_slice() != [*subject]
        || damage_inputs.as_slice() != [*controller, *amount]
        || *value <= 0
        || program.required_capabilities
            != BTreeSet::from([Capability::ControllerQuery, Capability::DamageProposal])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When enchanted creature dies, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.text(value.to_string());
    output.text(" damage to that creature's controller.");
    Ok(output.finish())
}

fn has_plain_resolution(ability: &AbilityDefinition) -> bool {
    ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.mode_choice.is_none()
        && ability.additional_costs.is_empty()
        && ability.captures.is_empty()
}

fn attached_creature_death(
    catalog: &DefinitionCatalog,
    trigger: &crate::TriggerDefinition,
) -> bool {
    let Some(creature) = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
    else {
        return false;
    };
    trigger.event == TriggerEventKind::ZoneChange
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == SourceTapCondition::Any
        && trigger.activation_cost_filter == TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
        && trigger.zone_change_reason == ZoneChangeReasonFilter::Any
        && trigger.object_filter == Some(TargetPredicate::PermanentTypes(vec![creature]))
        && trigger.controller_scope == TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.subject == TriggerSubject::AttachedObject
        && trigger.captures.is_empty()
        && trigger.observation_condition.is_none()
}

fn counter_from_tag(value: i64) -> Result<CounterKind, RulesTextErrorKind> {
    CounterKind::from_runtime_tag(value).ok_or(RulesTextErrorKind::InvalidProgramShape(
        "attached Aura damage counter",
    ))
}
