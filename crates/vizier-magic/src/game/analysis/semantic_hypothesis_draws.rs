//! Root-only alternatives for an opponent's redacted draw facts. A current
//! hand card may be a draw from this turn; the recipient cannot know which
//! one, and a draw may already have left the hand.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{DeterministicRng, PlayerId};

use crate::state::HistoryFactKind;
use crate::{SemanticReferenceGraph, SimulationError};

pub(super) fn sample(
    graph: &SemanticReferenceGraph,
    hands: &BTreeMap<PlayerId, Vec<CardDefId>>,
    seed: [u8; 32],
) -> Result<BTreeMap<PlayerId, BTreeMap<u32, u32>>, SimulationError> {
    let mut ordinals = BTreeMap::<PlayerId, Vec<u32>>::new();
    for fact in &graph.rules_history {
        if let HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = &fact.kind
            && *player != graph.viewer
        {
            ordinals.entry(*player).or_default().push(*ordinal);
        }
    }
    let mut assignments = BTreeMap::new();
    for (player, mut draws) in ordinals {
        let hand = hands
            .get(&player)
            .ok_or(SimulationError::InvalidObservation)?;
        draws.sort_unstable();
        if draws.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(SimulationError::InvalidObservation);
        }
        let mut available = (0..hand.len())
            .map(|slot| u32::try_from(slot).map_err(|_| SimulationError::WorkBudget))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rng = DeterministicRng::new_domain(
            b"vizier-semantic-drawn-hand-v1",
            &player.0.to_le_bytes(),
            seed,
            0,
        );
        let mut assigned = BTreeMap::new();
        for ordinal in draws {
            // The extra choice leaves this draw outside the current hand.
            // This is a broad allocation approximation, not a learned
            // likelihood for how an opponent played after drawing.
            let choices =
                u64::try_from(available.len() + 1).map_err(|_| SimulationError::WorkBudget)?;
            let pick = rng
                .uniform_index(choices)
                .map_err(|_| SimulationError::WorkBudget)?;
            let index = usize::try_from(pick.result).map_err(|_| SimulationError::WorkBudget)?;
            if index < available.len() {
                assigned.insert(ordinal, available.swap_remove(index));
            }
        }
        assignments.insert(player, assigned);
    }
    Ok(assignments)
}
