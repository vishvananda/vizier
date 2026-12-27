//! Emblems whose abilities observe changes of life totals, declarations of
//! attackers and activations of abilities (rules 113.6 and 114.4). An emblem
//! is in no index of the battlefield, so these collectors read it here.
//!
//! The work of one watched event is linear in the emblems of the command zone
//! and in their printed abilities.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, AbilityZone, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::ObjectRole;

/// One ability of one emblem.
pub(super) struct EmblemWatcher<'a> {
    pub(super) object: ObjectId,
    pub(super) controller: PlayerId,
    pub(super) ability: &'a AbilityDefinition,
}

/// Whether the object is an emblem. A scheme, a plane or a commander has its
/// own readers.
pub(super) fn is_emblem(query: RulesQuery<'_>, id: ObjectId) -> bool {
    query
        .object(id)
        .is_some_and(|object| matches!(object.role, ObjectRole::Emblem { .. }))
}

pub(super) fn watching(
    query: RulesQuery<'_>,
    event: TriggerEventKind,
) -> Result<Vec<EmblemWatcher<'_>>, EngineFault> {
    use super::triggers::step_sources::{command_source, command_zone};
    let mut watchers = Vec::new();
    for id in command_zone(query).filter(|id| is_emblem(query, *id)) {
        let (controller, definition) =
            command_source(query, id).ok_or(EngineFault::AbilityDefinition)?;
        let face = query
            .pack
            .default_face(definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        for ability in &face.abilities {
            let ability = query
                .pack
                .catalog()
                .ability(*ability)
                .ok_or(EngineFault::AbilityDefinition)?;
            if ability.active_zones.zones.contains(&AbilityZone::Command)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(event))
            {
                watchers.push(EmblemWatcher {
                    object: id,
                    controller,
                    ability,
                });
            }
        }
    }
    Ok(watchers)
}
