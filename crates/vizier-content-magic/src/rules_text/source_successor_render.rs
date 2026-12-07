//! Source-return triggers name their watched attachment and exact optional movement.
use super::fragments::{TokenBuilder, attached_subject};
use super::{AbilitySource, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityZone, DefinitionCatalog, TriggerEventKind, TriggerSubject};
use vizier_rules::RegionKind;
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached departure optional source return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || !ability.targets.is_empty()
        || trigger.object_filter.as_ref()
            != Some(&super::fragments::attached_aura_target(catalog, face)?.predicate)
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if *program != crate::source_successor_program::program(RegionKind::Graveyard, RegionKind::Hand)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(
        " is put into a graveyard, you may return this card from your graveyard to your hand.",
    );
    Ok(output.finish())
}
