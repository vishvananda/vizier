//! Rendering for a shared-type Aura return trigger.

use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter, attached_shared_type_return,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "shared-type Aura return trigger",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "shared-type Aura return program",
        ))?;
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("shared-type Aura return creature type"),
    )?;
    if trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter != Some(crate::TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.exclude_source
        || !ability.targets.is_empty()
        || !attached_shared_type_return::is_program(program)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared-type Aura return trigger",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "When enchanted creature dies, you may return this card from your graveyard to the battlefield attached to a creature that shares a creature type with that creature.".to_owned(),
    )])
}
