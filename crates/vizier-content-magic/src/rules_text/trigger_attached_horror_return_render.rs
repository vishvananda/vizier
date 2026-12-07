//! Reconstruct an attached-creature Horror condition and Aura return.
use super::token::RulesTextErrorKind;
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached Horror return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || !super::trigger_attached_damage_token_render::unqualified(trigger)
        || ability.activation.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !crate::attached_source_return::valid_capture(ability, catalog)
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::DiesOrExiled
        || trigger.subject != crate::TriggerSubject::AttachedObjectMatching
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.object_filter
            != Some(crate::TargetPredicate::PermanentSubtypes(vec![
                catalog
                    .registries
                    .subtypes
                    .id_for("Horror")
                    .ok_or_else(invalid)?,
            ]))
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_none_or(|program| !crate::attached_source_return::is_program(program, false))
    {
        return Err(invalid());
    }
    Ok(vec![super::RulesTextToken::Text(
        "When enchanted creature dies, if that creature was a Horror, return this card to its owner's hand."
            .to_owned(),
    )])
}
