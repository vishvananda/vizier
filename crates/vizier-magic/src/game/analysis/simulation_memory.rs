//! Memory constraints come from public lifecycle facts, never hidden grants.

use crate::game::semantic_setup::SemanticSetup;
use crate::state::{OpeningHandStatus, RuleTag, RulesSource, ZoneKind};
use crate::{SimulationError, SimulationMemoryBasis, SimulationObservation};
use vizier_core::PlayerId;

impl SimulationObservation {
    pub(in crate::game) fn memory_basis_from_public_facts(&self) -> SimulationMemoryBasis {
        if facts_supported(self) {
            SimulationMemoryBasis::StandardMulliganOnly
        } else {
            SimulationMemoryBasis::Unsupported
        }
    }
}

pub(super) fn validate(observation: &SimulationObservation) -> Result<(), SimulationError> {
    if observation.memory_basis != SimulationMemoryBasis::StandardMulliganOnly
        || !facts_supported(observation)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(())
}

fn facts_supported(observation: &SimulationObservation) -> bool {
    observation.zones.iter().all(|zone| {
        if zone.kind == ZoneKind::Hand {
            return zone.positions.is_empty()
                && if zone.owner == Some(observation.viewer) {
                    zone.known.len() == zone.count as usize
                } else {
                    zone.known.is_empty()
                };
        }
        if zone.kind != ZoneKind::Library {
            return true;
        }
        let Some(owner) = zone.owner else {
            return false;
        };
        let Some(count) = remembered(observation, owner, zone.count) else {
            return false;
        };
        if owner != observation.viewer {
            return zone.known.is_empty() && zone.positions.is_empty();
        }
        zone.known.len() == count as usize
            && zone.positions.len() == count as usize
            && zone.positions.iter().enumerate().all(|(index, position)| {
                usize::try_from(position.index) == Ok(index)
                    && zone
                        .known
                        .iter()
                        .filter(|card| card.handle == position.card)
                        .count()
                        == 1
            })
    })
}

fn remembered(
    observation: &SimulationObservation,
    player: PlayerId,
    library_count: u32,
) -> Option<u32> {
    let state = observation
        .players
        .iter()
        .find(|entry| entry.id == player)?
        .opening_hand;
    if !state.is_valid() || state.free_mulligans != 0 {
        return None;
    }
    Some(if state.status == OpeningHandStatus::Bottoming {
        0
    } else {
        state.bottom_count().min(library_count)
    })
}

/// The engine is newly constructed from an independent hypothesis. Each actor
/// remembers that hypothesis's own bottom cards; no live opponent identity is read.
pub(super) fn install(
    construction: &mut SemanticSetup,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    validate(observation)?;
    for player in &observation.players {
        let engine = construction.engine();
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(player.id)));
        let count = remembered(
            observation,
            player.id,
            u32::try_from(library.len()).map_err(|_| SimulationError::Construction)?,
        )
        .ok_or(SimulationError::IncompleteKnowledge)?;
        let cards = library[..count as usize].to_vec();
        let events = crate::game::knowledge::objects_mutations_with(
            engine.rules_query(),
            &RulesSource::Rule(RuleTag(103)),
            &[player.id],
            &cards,
            &crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
        )
        .map_err(|_| SimulationError::Construction)?;
        if !events.is_empty() {
            construction
                .stage(events)
                .map_err(|_| SimulationError::Construction)?;
        }
    }
    Ok(())
}
