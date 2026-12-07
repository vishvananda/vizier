//! Render an ordinary source counter query followed by its placement proposal.
use super::fragments::{TokenBuilder, ability_activation_prefix, object_subject};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, CounterKind, DefinitionCatalog,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("double source counters");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let Some(Operation::ConstInt { value, .. }) = program.operations.first() else {
        return Err(invalid());
    };
    let counter = CounterKind::from_runtime_tag(*value).ok_or_else(invalid)?;
    let kind = match ability.kind {
        AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        _ => return Err(invalid()),
    };
    if !ability.targets.is_empty()
        || program != &crate::paradox_program::double_source_counters(counter, kind)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if kind == ProgramKind::Resolution {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("Double");
    } else {
        append_trigger(&mut output, catalog, face, ability)?;
        output.text("double");
    }
    output.text(" the number of ");
    output.text(counter.source_name());
    output.text(" counters on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn append_trigger(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("counter doubling trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.from_zone.is_some()
        || trigger.exclude_source
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    if trigger.event == TriggerEventKind::ZoneChange {
        super::landfall_render::require_land_entry(catalog, ability)?;
        if catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|entry| entry.external_id == "trigger.landfall_double_source_counters")
        {
            output.text("Landfall — ");
        }
        output.text("Whenever a land you control enters, ");
        return Ok(());
    }
    if trigger.object_filter.is_some() || trigger.to_zone.is_some() {
        return Err(invalid());
    }
    match (trigger.event, trigger.step, trigger.subject) {
        (TriggerEventKind::StepOrPhase, Some(TriggerStep::Upkeep), TriggerSubject::Any) => {
            output.text("At the beginning of your upkeep, ");
        }
        (TriggerEventKind::AttackersDeclared, None, TriggerSubject::Source) => {
            output.text("Whenever ");
            output.extend(object_subject(catalog, face, false));
            output.text(" attacks, ");
        }
        _ => return Err(invalid()),
    }
    Ok(())
}
