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
    let definitions = characteristics
        .abilities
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
            .ability_instance_count(source, id, &characteristics.abilities)
            .map_err(|_| EngineFault::Characteristics)
    })?
    .into_iter()
    .filter_map(|id| query.pack.catalog().ability(id))
    .collect())
}
