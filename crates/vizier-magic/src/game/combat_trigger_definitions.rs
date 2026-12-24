//! Trigger observation retains each printed and independently granted instance.
use super::{EngineFault, MagicEngine};
use vizier_content_magic::{AbilityDefinition, AbilityKind, AbilityTrait, TriggerEventKind};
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
