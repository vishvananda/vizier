//! Sample the current physical card corresponding to each retained snapshot.
//! A hidden successor is a root-only slot, never an exported identity link.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{augment, shuffle};
use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, CardPack, SemanticHiddenCardSlot, SemanticReferenceGraph,
    SemanticRootHypothesis, SemanticRowRepresentation, SimulationError,
};
use vizier_content_magic::CardDefId;
use vizier_core::{DeterministicRng, PlayerId};

#[derive(Clone, Copy)]
enum Link {
    Visible(AnalysisHandle),
    Hidden(SemanticHiddenCardSlot),
}

pub(super) fn sample(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
    hypothesis: &mut SemanticRootHypothesis,
    rng: &mut DeterministicRng,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let strict = super::super::source_successors::required(pack.catalog(), graph);
    let mut incarnations = std::collections::BTreeSet::new();
    let snapshots = graph
        .snapshots
        .iter()
        .filter(|row| {
            !row.representation.leaves_no_card()
                && match row.incarnation {
                    crate::SemanticIncarnation::Present(_) => false,
                    crate::SemanticIncarnation::Departed(incarnation) => {
                        incarnations.insert(incarnation)
                    }
                }
        })
        .collect::<Vec<_>>();
    if snapshots.is_empty() {
        return Ok(());
    }
    let mut successors = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .filter(|row| !row.representation.leaves_no_card())
        .filter_map(|row| {
            let definition = row
                .representation
                .card_definition()
                .or_else(|| hypothesis.opaque_cards.get(&row.handle).copied())?;
            Some((Link::Visible(row.handle), row.owner, definition))
        })
        .collect::<Vec<_>>();
    private_candidates(graph, hypothesis, &mut successors)?;
    let concurrent = concurrent_present_objects(graph);
    let mut candidates = snapshots
        .iter()
        .map(|snapshot| {
            let crate::SemanticIncarnation::Departed(incarnation) = snapshot.incarnation else {
                return Vec::new();
            };
            let concurrent = concurrent.get(&incarnation);
            successors
                .iter()
                .enumerate()
                .filter_map(|(index, (link, owner, definition))| {
                    let permitted = match &snapshot.representation {
                        SemanticRowRepresentation::Known(_) => {
                            snapshot.representation.card_definition() == Some(*definition)
                        }
                        SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                            profile.permits_card(pack, *definition)
                        }
                    };
                    let distinct =
                        !matches!(link, Link::Visible(handle) if concurrent.is_some_and(|objects| objects.contains(handle)));
                    (snapshot.owner == *owner && permitted && distinct).then_some(index)
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for choices in &mut candidates {
        shuffle(choices, rng).ok_or(Error::WorkBudget)?;
    }
    let mut order = (0..snapshots.len()).collect::<Vec<_>>();
    order.sort_by_key(|index| candidates[*index].len());
    let mut assigned = vec![None; successors.len()];
    let mut retired = Vec::new();
    for snapshot in order {
        let mut visited = vec![false; successors.len()];
        if !augment(snapshot, &candidates, &mut assigned, &mut visited) {
            // A removed editor card can retain a source or target snapshot
            // without any current card to assign. This historical witness
            // consumes no hidden slot and grants no current identity link.
            let definition = snapshots[snapshot]
                .representation
                .card_definition()
                .ok_or(Error::IncompleteKnowledge)?;
            retired.push((snapshot, definition));
        }
    }
    for (snapshot, definition) in retired {
        for row in graph
            .snapshots
            .iter()
            .filter(|row| row.incarnation == snapshots[snapshot].incarnation)
        {
            hypothesis.retired_successors.insert(row.handle, definition);
        }
    }
    for (successor, snapshot) in assigned.into_iter().enumerate() {
        let Some(snapshot) = snapshot else { continue };
        let indirect = strict.contains(&snapshots[snapshot].handle)
            && rng.uniform_index(2).map_err(|_| Error::WorkBudget)?.result == 1;
        for row in graph
            .snapshots
            .iter()
            .filter(|row| row.incarnation == snapshots[snapshot].incarnation)
        {
            if indirect {
                hypothesis.indirect_successors.insert(row.handle);
            }
            match successors[successor].0 {
                Link::Visible(successor) => {
                    hypothesis.successors.insert(row.handle, successor);
                }
                Link::Hidden(slot) => {
                    hypothesis.hidden_successors.insert(row.handle, slot);
                }
            }
        }
    }
    Ok(())
}

/// A captured relation proves both occurrences coexisted. Its still-present
/// endpoint cannot be this departed physical card's successor. Collect once
/// per explicit incarnation, including all captures of that incarnation.
fn concurrent_present_objects(
    graph: &SemanticReferenceGraph,
) -> std::collections::BTreeMap<
    crate::SemanticPastIncarnationHandle,
    std::collections::BTreeSet<AnalysisHandle>,
> {
    let mut result = std::collections::BTreeMap::<_, std::collections::BTreeSet<_>>::new();
    for snapshot in &graph.snapshots {
        let crate::SemanticIncarnation::Departed(incarnation) = snapshot.incarnation else {
            continue;
        };
        for endpoint in snapshot
            .relations
            .iter()
            .flat_map(|relation| [relation.from, relation.to])
        {
            if let crate::state::RelationEndpoint::Object(
                crate::SemanticObjectReference::Present(handle),
            ) = endpoint
            {
                result.entry(incarnation).or_default().insert(handle);
            }
        }
    }
    result
}

fn private_candidates(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    candidates: &mut Vec<(Link, PlayerId, CardDefId)>,
) -> Result<(), SimulationError> {
    for (zone, players) in [
        (ZoneKind::Hand, &hypothesis.hands),
        (ZoneKind::Library, &hypothesis.libraries),
    ] {
        for (owner, cards) in players {
            let other_hand = graph
                .visible_other_hands
                .iter()
                .filter(|card| card.owner == *owner)
                .collect::<Vec<_>>();
            for (index, definition) in cards.iter().copied().enumerate() {
                let index = u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?;
                let visible = match zone {
                    ZoneKind::Hand if *owner == graph.viewer => graph
                        .recipient_hand
                        .get(index as usize)
                        .map(|card| card.handle),
                    ZoneKind::Hand => other_hand.get(index as usize).map(|card| card.handle),
                    ZoneKind::Library => graph
                        .prior_revealed_draws
                        .iter()
                        .chain(graph.revealed_draw.iter())
                        .chain(graph.visible_library.iter())
                        .find(|card| card.owner == *owner && card.depth == index)
                        .map(|card| card.handle),
                    ZoneKind::Graveyard
                    | ZoneKind::Battlefield
                    | ZoneKind::Stack
                    | ZoneKind::Exile
                    | ZoneKind::Command
                    | ZoneKind::Ante => unreachable!(),
                };
                let link = visible.map_or(
                    Link::Hidden(SemanticHiddenCardSlot {
                        owner: *owner,
                        zone,
                        index,
                    }),
                    Link::Visible,
                );
                candidates.push((link, *owner, definition));
            }
        }
    }
    Ok(())
}
