use vizier_rules::ActionKind;

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage sacrifice trigger",
        ))?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::DamagedAttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage sacrifice trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage sacrifice resolution",
        ))?;
    ProgramDecoder::new(program)?.require_action(ActionKind::SacrificeObject)?;

    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" is dealt damage, sacrifice this Aura.");
    Ok(output.finish())
}
