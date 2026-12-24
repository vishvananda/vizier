//! Trigger sources retained when a card's hand ability observes its own discard.

use super::{TriggerSource, zone_at};
use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{DiscardCause, ObjectReference, ZoneChangeBatch, ZoneMoveReason};
use vizier_content_magic::{AbilityZone, TriggerSubject, ZoneChangeReasonFilter};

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
        // A cycling trigger on the card itself observes the new incarnation,
        // wherever the cost moved it (702.29c). Ordinary hand observers still
        // look back at the discarded card. Never collect both for one trigger.
        if transition.reason == ZoneMoveReason::Discard(DiscardCause::Cycling) {
            for successor in &transition.successors {
                let id = successor.object.id;
                let Some(object) = query.object(id) else {
                    continue;
                };
                let zone = zone_at(query, object.location)?;
                // Battlefield sources are already collected from their live abilities.
                if zone == AbilityZone::Battlefield {
                    continue;
                }
                let current = query
                    .current_characteristics_shared(id)
                    .map_err(|_| EngineFault::Characteristics)?;
                let abilities: Vec<_> = current
                    .abilities
                    .iter()
                    .copied()
                    .filter(|ability| {
                        query
                            .pack
                            .catalog()
                            .ability(*ability)
                            .is_some_and(|ability| {
                                ability.active_zones.zones.contains(&zone)
                                    && ability.trigger.as_ref().is_some_and(|trigger| {
                                        trigger.subject == TriggerSubject::Source
                                            && trigger.zone_change_reason
                                                == ZoneChangeReasonFilter::Cycling
                                    })
                            })
                    })
                    .collect();
                if !abilities.is_empty() {
                    sources.push(TriggerSource {
                        address: query.address(),
                        reference: ObjectReference::Live(id),
                        old_object: transition.old_object,
                        abilities,
                        controller: query.owner(id).ok_or(EngineFault::CreatureOwner)?,
                        last_known: false,
                        stack_source: false,
                    });
                }
            }
        }
        let abilities: Vec<_> = query
            .pack
            .zone_change_trigger_definitions(definition)
            .filter(|ability| {
                ability.active_zones.zones.contains(&AbilityZone::Hand)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.zone_change_reason != ZoneChangeReasonFilter::Cycling
                    })
            })
            .map(|ability| ability.id)
            .collect();
        if abilities.is_empty() {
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
            abilities,
            controller,
            last_known: true,
            stack_source: false,
        });
    }
    Ok(sources)
}
