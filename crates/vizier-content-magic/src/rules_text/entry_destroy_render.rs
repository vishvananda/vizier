//! Ordinary source-entry destruction uses the canonical target/action decoder.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject, target_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source-entry targeted destruction");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.minimum != 1 || target.maximum != 1 {
        return Err(invalid());
    }
    let program = resolution_program(catalog, ability)?;
    if !ProgramDecoder::new(program)?.destroy_target()? {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}
