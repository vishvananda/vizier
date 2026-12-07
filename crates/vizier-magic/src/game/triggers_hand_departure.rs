//! Trigger sources retained when a card's hand ability observes its own discard.

use super::{TriggerSource, zone_at};
use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, ZoneChangeBatch, ZoneMoveReason};
use vizier_content_magic::AbilityZone;

pub(super) fn sources(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
) -> Result<Vec<TriggerSource>, EngineFault> {
    let mut sources = Vec::new();
    if batch.game != query.address().game {
        return Ok(sources);
    }
    for transition in &batch.transitions {
        if !matches!(transition.reason, ZoneMoveReason::Discard(_))
            || zone_at(query, transition.from.location)? != AbilityZone::Hand
        {
            continue;
        }
        let Some(definition) = super::super::card_definition(&transition.last_known.object) else {
            continue;
        };
        if !query
            .pack
            .zone_change_trigger_definitions(definition)
            .any(|ability| ability.active_zones.zones.contains(&AbilityZone::Hand))
        {
            continue;
        }
        let Some(controller) = transition
            .successors
            .iter()
            .find_map(|successor| query.owner(successor.object.id))
        else {
            continue;
        };
        sources.push(TriggerSource {
            address: query.address(),
            reference: ObjectReference::LastKnown(transition.last_known.id),
            old_object: transition.old_object,
            abilities: query
                .pack
                .zone_change_trigger_definitions(definition)
                .map(|ability| ability.id)
                .collect(),
            controller,
            last_known: true,
            stack_source: false,
        });
    }
    Ok(sources)
}
