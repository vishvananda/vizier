//! Hypothesized physical continuity after permitted object departures.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;
use vizier_core::{DeterministicRng, PlayerId};

use crate::{
    AnalysisIdentity, MAX_SIMULATION_PAST_OBJECTS, SimulationObservation, SimulationPastCard,
    SimulationPastHandle, SimulationProfileId, state::ZoneKind,
};

use super::{SamplingError, random_index};

pub(super) fn sample(
    observation: &SimulationObservation,
    rng: &mut DeterministicRng,
) -> Result<Vec<SimulationPastCard>, SamplingError> {
    let history = history(observation)?;
    if history.is_empty() {
        return Ok(Vec::new());
    }
    let mut available = BTreeMap::<_, Vec<_>>::new();
    let mut current_handles = BTreeSet::new();
    for zone in observation
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Graveyard)
    {
        if zone.count as usize != zone.known.len() {
            return Err(SamplingError::IncompleteKnowledge);
        }
        for card in &zone.known {
            if zone.owner != Some(card.owner)
                || card.handle.0 == 0
                || !current_handles.insert(card.handle)
            {
                return Err(SamplingError::InvalidObservation);
            }
            available
                .entry((card.owner, card.definition))
                .or_default()
                .push(card.handle);
        }
    }
    for candidates in available.values_mut() {
        candidates.sort_unstable();
    }
    history
        .into_iter()
        .map(|(past, owner, definition)| {
            let candidates = available
                .get_mut(&(owner, definition))
                .ok_or(SamplingError::InconsistentCounts)?;
            let index = random_index(rng, candidates.len())?;
            Ok(SimulationPastCard {
                past,
                current_card: candidates.swap_remove(index),
            })
        })
        .collect()
}

fn history(
    observation: &SimulationObservation,
) -> Result<Vec<(SimulationPastHandle, PlayerId, CardDefId)>, SamplingError> {
    let count = observation.past_permanents.len() + observation.past_spells.len();
    if count > MAX_SIMULATION_PAST_OBJECTS {
        return Err(SamplingError::LimitExceeded);
    }
    if (!observation.past_permanents.is_empty() && !observation.profile.supports_abilities())
        || (!observation.past_spells.is_empty()
            && observation.profile != SimulationProfileId::DeclaredTargetedSpellsV1)
    {
        return Err(SamplingError::IncompleteKnowledge);
    }
    let mut history = Vec::with_capacity(count);
    for past in &observation.past_permanents {
        let AnalysisIdentity::Card(definition) = past.facts.identity else {
            return Err(SamplingError::IncompleteKnowledge);
        };
        if past.facts.owner != past.facts.controller {
            return Err(SamplingError::OwnershipConstraints);
        }
        history.push((past.handle, past.facts.owner, definition));
    }
    for past in &observation.past_spells {
        if past.owner != past.controller {
            return Err(SamplingError::OwnershipConstraints);
        }
        history.push((past.handle, past.owner, past.definition));
    }
    history.sort_unstable();
    if history.iter().any(|(handle, _, _)| handle.0 == 0)
        || history.windows(2).any(|pair| pair[0].0 == pair[1].0)
    {
        return Err(SamplingError::InvalidObservation);
    }
    Ok(history)
}
