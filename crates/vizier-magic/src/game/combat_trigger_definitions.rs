//! Trigger observation retains each printed and independently granted instance.
use super::{EngineFault, MagicEngine};
use crate::state::ObjectRole;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, TriggerEventKind,
};
use vizier_core::ObjectId;

pub(super) fn definitions(
    engine: &MagicEngine,
    source: ObjectId,
    event: TriggerEventKind,
) -> Result<Vec<&AbilityDefinition>, EngineFault> {
    definitions_with_query(engine.rules_query(), source, event)
}

pub(super) fn definitions_with_query(
    query: super::query::RulesQuery<'_>,
    source: ObjectId,
    event: TriggerEventKind,
) -> Result<Vec<&AbilityDefinition>, EngineFault> {
    let characteristics = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    current_instances(query, source, event, &characteristics.abilities)
}

/// A trigger belongs to its current host, including every active grant.
/// Callers observing the host's controller already have its ability list.
pub(super) fn current_instances<'a>(
    query: super::query::RulesQuery<'a>,
    source: ObjectId,
    event: TriggerEventKind,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Result<Vec<&'a AbilityDefinition>, EngineFault> {
    let permanent = query
        .object(source)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)));
    let definitions = abilities
        .iter()
        .copied()
        .filter_map(|ability| query.pack.catalog().ability(ability))
        .filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(event))
                && ability.programs.resolution.is_some()
                && !(permanent && waits_elsewhere(ability))
        })
        .map(|ability| ability.id);
    Ok(vizier_engine::trigger::expand_instances(definitions, |id| {
        query
            .ability_instance_count(source, id, abilities)
            .map_err(|_| EngineFault::Characteristics)
    })?
    .into_iter()
    .filter_map(|id| query.pack.catalog().ability(id))
    .collect())
}

/// An ability that names its zones and leaves out the battlefield does not
/// function on a permanent (rules 113.6 and 113.6m).
fn waits_elsewhere(ability: &AbilityDefinition) -> bool {
    let zones = &ability.active_zones.zones;
    !zones.is_empty() && !zones.contains(&AbilityZone::Battlefield)
}
