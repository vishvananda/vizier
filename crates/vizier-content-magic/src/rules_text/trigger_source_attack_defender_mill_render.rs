//! Render an attack trigger whose captured defending player mills.
use super::super::fragments::{TokenBuilder, source_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerCapture, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("source attacks defending player mill");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.captures != [TriggerCapture::DefendingPlayer]
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let count = super::super::mill_decode::controller_mill_count(program)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" attacks, defending player mills ");
    super::super::zone_render::append_card_count(&mut output, i64::from(count));
    output.text(".");
    Ok(output.finish())
}
