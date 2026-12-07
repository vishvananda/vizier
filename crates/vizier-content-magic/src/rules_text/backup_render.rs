//! Source-blind backup rendering validates its typed trigger and resolution.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("backup entry trigger and resolution");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let (amount, grants) = crate::backup::decode_resolution(program).ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.targets.len() != 1
        || grants == ability.programs.continuous.is_empty()
    {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if target.predicate != crate::TargetPredicate::PermanentTypes(vec![creature])
        || target.minimum != 1
        || target.maximum != 1
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(format!("Backup {amount}"))])
}
