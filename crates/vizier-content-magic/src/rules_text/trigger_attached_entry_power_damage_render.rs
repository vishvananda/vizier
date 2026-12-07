use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Aura entry tap and power damage trigger",
        ))?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura entry tap and power damage trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Aura entry tap and power damage resolution",
        ))?;
    ProgramDecoder::new(program)?;
    if !is_attached_entry_tap_and_power_damage_program(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura entry tap and power damage operations",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text(
        "When this Aura enters, tap enchanted creature. It deals damage to you equal to its power.",
    );
    Ok(output.finish())
}

fn is_attached_entry_tap_and_power_damage_program(program: &vizier_rules::Program) -> bool {
    crate::attached_entry_power_damage_program::is_program(program)
}
