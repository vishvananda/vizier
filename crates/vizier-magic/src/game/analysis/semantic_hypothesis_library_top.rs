//! Condition an anonymous issued top occurrence without disclosing its definition.
use crate::recipient::knowledge::ZoneKnowledge;
use crate::{CardPack, SemanticHiddenRights, SemanticReferenceGraph, SimulationError};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::CardDefId;
use vizier_core::{DeterministicRng, PlayerId};

pub(super) fn eligible(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
    owner: PlayerId,
    pool: &BTreeMap<CardDefId, u32>,
) -> Result<Option<BTreeSet<CardDefId>>, SimulationError> {
    graph.validate_library_cast_sources()?;
    let Some(source) = graph
        .library_cast_sources
        .iter()
        .find(|source| source.owner == owner)
    else {
        return Ok(None);
    };
    // This source belongs to the recipient. Its hand is completely known,
    // so a fixed opaque assignment fixes the remaining library composition.
    let allowed = pool
        .iter()
        .filter_map(|(card, count)| {
            (*count > 0
                && [false, true].into_iter().all(|back| {
                    let offered = if back { source.back } else { source.front };
                    !offered
                        || graph.library_cast_definition_allowed(pack, owner, Some(*card), back)
                }))
            .then_some(*card)
        })
        .collect::<BTreeSet<_>>();
    if allowed.is_empty() {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(Some(allowed))
}

pub(super) fn condition(
    cards: &mut [CardDefId],
    library: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
    allowed: Option<&BTreeSet<CardDefId>>,
    rng: &mut DeterministicRng,
) -> Result<(), SimulationError> {
    let Some(allowed) = allowed else {
        return Ok(());
    };
    let fixed = |depth: usize| {
        u32::try_from(depth).is_ok_and(|depth| {
            library.record().positions.contains_key(&depth)
                || rights.library_positions.contains_key(&depth)
        })
    };
    if fixed(0) {
        return if cards.first().is_some_and(|card| allowed.contains(card)) {
            Ok(())
        } else {
            Err(SimulationError::InvalidObservation)
        };
    }
    let slots = cards
        .iter()
        .enumerate()
        .filter_map(|(depth, card)| (!fixed(depth) && allowed.contains(card)).then_some(depth))
        .collect::<Vec<_>>();
    if slots.is_empty() {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let index = rng
        .uniform_index(u64::try_from(slots.len()).map_err(|_| SimulationError::WorkBudget)?)
        .map_err(|_| SimulationError::WorkBudget)?
        .result;
    let slot = slots[usize::try_from(index).map_err(|_| SimulationError::WorkBudget)?];
    // Exchangeability of unpinned slots gives the conditional uniform order:
    // choose a labelled eligible copy uniformly, move it to top, retain every pin.
    cards.swap(0, slot);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SemanticLocation, SemanticRegionHandle};

    fn zone(count: u32, positions: BTreeMap<u32, CardDefId>) -> ZoneKnowledge {
        ZoneKnowledge::restore(crate::recipient::knowledge::ZoneKnowledgeRecord {
            location: SemanticLocation {
                region: SemanticRegionHandle(1),
                container: None,
            },
            count,
            minimum: positions
                .values()
                .fold(BTreeMap::new(), |mut counts, card| {
                    *counts.entry(*card).or_insert(0) += 1;
                    counts
                }),
            positions,
            withdrawn: 0,
        })
        .unwrap()
    }

    #[test]
    fn rare_castable_top_sampling_preserves_other_positions_and_every_copy() {
        let other = CardDefId::from_index(1);
        let castable = CardDefId::from_index(2);
        let library = zone(60, BTreeMap::from([(17, other)]));
        let allowed = BTreeSet::from([castable]);
        for seed in 0..16 {
            let mut cards = vec![other; 60];
            cards[59] = castable;
            let mut rng = DeterministicRng::new_domain(b"top-condition-test", &[], [seed; 32], 0);
            condition(
                &mut cards,
                &library,
                &SemanticHiddenRights::default(),
                Some(&allowed),
                &mut rng,
            )
            .unwrap();
            assert_eq!(cards[0], castable);
            assert_eq!(cards[17], other);
            assert_eq!(cards.iter().filter(|card| **card == castable).count(), 1);
            assert_eq!(cards.iter().filter(|card| **card == other).count(), 59);
        }
    }

    #[test]
    fn castable_top_sampling_refuses_a_conflicting_known_top_or_pinned_only_candidate() {
        let other = CardDefId::from_index(1);
        let castable = CardDefId::from_index(2);
        let allowed = BTreeSet::from([castable]);
        for positions in [
            BTreeMap::from([(0, other)]),
            BTreeMap::from([(1, castable)]),
        ] {
            let library = zone(2, positions);
            let mut cards = vec![other, castable];
            let mut rng = DeterministicRng::new_domain(b"top-condition-test", &[], [1; 32], 0);
            assert!(
                condition(
                    &mut cards,
                    &library,
                    &SemanticHiddenRights::default(),
                    Some(&allowed),
                    &mut rng
                )
                .is_err()
            );
            assert_eq!(cards, [other, castable]);
        }
    }
}
