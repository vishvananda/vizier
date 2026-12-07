//! Reconcile sampled historical links with the diagnostic world's hidden cards.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CardDefId, CardPack, PlayerId, SemanticHiddenCardSlot, SemanticIncarnation,
    SemanticOpaqueFaceDown, SemanticReferenceGraph, SemanticRootHypothesis,
    SemanticRowRepresentation, SemanticSnapshotHandle, ZoneKind,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
enum IdentityConstraint {
    Known(CardDefId),
    Opaque(SemanticOpaqueFaceDown),
}

struct HiddenSuccessorGroup {
    handles: Vec<SemanticSnapshotHandle>,
    owner: PlayerId,
    constraints: Vec<IdentityConstraint>,
}

#[derive(Clone, Copy)]
struct HiddenCandidate {
    slot: SemanticHiddenCardSlot,
    definition: CardDefId,
}

/// Keep sampled successor slots valid after the audit substitutes native hidden zones.
pub(super) fn reconcile(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
    hypothesis: &mut SemanticRootHypothesis,
) -> Result<(), &'static str> {
    let groups = hidden_successor_groups(graph, hypothesis)?;
    if groups.is_empty() {
        return Ok(());
    }
    let candidates = hidden_candidates(graph, hypothesis)?;
    reconcile_groups(&groups, &candidates, hypothesis, |group, definition| {
        group.constraints.iter().all(|constraint| match constraint {
            IdentityConstraint::Known(known) => *known == definition,
            IdentityConstraint::Opaque(profile) => profile.permits_card(pack, definition),
        })
    })
}

fn hidden_successor_groups(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<Vec<HiddenSuccessorGroup>, &'static str> {
    let mut incarnations = BTreeMap::new();
    for snapshot in &graph.snapshots {
        let incarnation = match snapshot.incarnation {
            SemanticIncarnation::Present(_) => continue,
            SemanticIncarnation::Departed(incarnation) => incarnation,
        };
        if snapshot.representation.is_token() {
            continue;
        }
        incarnations
            .entry(incarnation)
            .or_insert_with(Vec::new)
            .push(snapshot);
    }

    let mut groups = Vec::new();
    for snapshots in incarnations.into_values() {
        let first = snapshots.first().ok_or("empty snapshot incarnation")?;
        let Some(slot) = hypothesis.hidden_successors.get(&first.handle).copied() else {
            if snapshots
                .iter()
                .any(|snapshot| hypothesis.hidden_successors.contains_key(&snapshot.handle))
            {
                return Err("partial sampled hidden successor group");
            }
            continue;
        };
        if snapshots.iter().any(|snapshot| {
            snapshot.owner != first.owner
                || hypothesis.hidden_successors.get(&snapshot.handle) != Some(&slot)
                || hypothesis.successors.contains_key(&snapshot.handle)
        }) {
            return Err("inconsistent sampled hidden successor group");
        }
        let constraints = snapshots
            .iter()
            .map(|snapshot| match &snapshot.representation {
                SemanticRowRepresentation::Known(representation) => representation
                    .card_definition()
                    .map(IdentityConstraint::Known)
                    .ok_or("known snapshot has no card definition"),
                SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                    Ok(IdentityConstraint::Opaque(profile.clone()))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        groups.push(HiddenSuccessorGroup {
            handles: snapshots.iter().map(|snapshot| snapshot.handle).collect(),
            owner: first.owner,
            constraints,
        });
    }
    Ok(groups)
}

fn hidden_candidates(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<Vec<HiddenCandidate>, &'static str> {
    let mut visible_library = BTreeSet::new();
    for card in graph
        .prior_revealed_draws
        .iter()
        .chain(&graph.revealed_draw)
        .chain(&graph.visible_library)
    {
        visible_library.insert((card.owner, card.depth));
    }

    let mut candidates = Vec::new();
    for (owner, cards) in &hypothesis.hands {
        let visible_count = if *owner == graph.viewer {
            graph.recipient_hand.len()
        } else {
            graph
                .visible_other_hands
                .iter()
                .filter(|card| card.owner == *owner)
                .count()
        };
        for (index, definition) in cards.iter().copied().enumerate().skip(visible_count) {
            candidates.push(HiddenCandidate {
                slot: SemanticHiddenCardSlot {
                    owner: *owner,
                    zone: ZoneKind::Hand,
                    index: u32::try_from(index).map_err(|_| "hand index exceeds root range")?,
                },
                definition,
            });
        }
    }
    for (owner, cards) in &hypothesis.libraries {
        for (index, definition) in cards.iter().copied().enumerate() {
            let depth = u32::try_from(index).map_err(|_| "library index exceeds root range")?;
            if visible_library.contains(&(*owner, depth)) {
                continue;
            }
            candidates.push(HiddenCandidate {
                slot: SemanticHiddenCardSlot {
                    owner: *owner,
                    zone: ZoneKind::Library,
                    index: depth,
                },
                definition,
            });
        }
    }
    Ok(candidates)
}

fn reconcile_groups(
    groups: &[HiddenSuccessorGroup],
    candidates: &[HiddenCandidate],
    hypothesis: &mut SemanticRootHypothesis,
    permits: impl Fn(&HiddenSuccessorGroup, CardDefId) -> bool,
) -> Result<(), &'static str> {
    let eligible = groups
        .iter()
        .map(|group| {
            candidates
                .iter()
                .enumerate()
                .filter_map(|(index, candidate)| {
                    (candidate.slot.owner == group.owner && permits(group, candidate.definition))
                        .then_some(index)
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    if eligible.iter().any(Vec::is_empty) {
        return Err("native hidden zones have no matching successor slot");
    }

    let mut order = (0..groups.len()).collect::<Vec<_>>();
    order.sort_by_key(|group| eligible[*group].len());
    let mut assigned = vec![None; candidates.len()];
    for group in order {
        let mut visited = vec![false; candidates.len()];
        if !augment(group, &eligible, &mut assigned, &mut visited) {
            return Err("native hidden successors have no distinct matching slots");
        }
    }

    let mut selected = vec![None; groups.len()];
    for (candidate, group) in assigned.into_iter().enumerate() {
        if let Some(group) = group {
            selected[group] = Some(candidate);
        }
    }
    let mut links = hypothesis.hidden_successors.clone();
    for (group_index, group) in groups.iter().enumerate() {
        let candidate =
            selected[group_index].ok_or("matched hidden successor group has no slot")?;
        let slot = candidates[candidate].slot;
        for handle in &group.handles {
            links.insert(*handle, slot);
        }
    }
    hypothesis.hidden_successors = links;
    Ok(())
}

fn augment(
    group: usize,
    eligible: &[Vec<usize>],
    assigned: &mut [Option<usize>],
    visited: &mut [bool],
) -> bool {
    for candidate in &eligible[group] {
        let candidate = *candidate;
        if visited[candidate] {
            continue;
        }
        visited[candidate] = true;
        let previous = assigned[candidate];
        match previous {
            None => {
                assigned[candidate] = Some(group);
                return true;
            }
            Some(previous) => {
                if augment(previous, eligible, assigned, visited) {
                    assigned[candidate] = Some(group);
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(dead_code, reason = "called by the library's runner regression test")]
pub(super) fn assert_native_hidden_world_rebinds_stale_sampled_successor() {
    let player = PlayerId(1);
    let handle = SemanticSnapshotHandle(7);
    let expected = CardDefId::from_index(3);
    let sampled = CardDefId::from_index(9);
    let expected_slot = SemanticHiddenCardSlot {
        owner: player,
        zone: ZoneKind::Library,
        index: 2,
    };
    let sampled_slot = SemanticHiddenCardSlot {
        owner: player,
        zone: ZoneKind::Library,
        index: 8,
    };
    let groups = [HiddenSuccessorGroup {
        handles: vec![handle],
        owner: player,
        constraints: vec![IdentityConstraint::Known(expected)],
    }];
    let candidates = [
        HiddenCandidate {
            slot: sampled_slot,
            definition: sampled,
        },
        HiddenCandidate {
            slot: expected_slot,
            definition: expected,
        },
    ];
    let mut hypothesis = SemanticRootHypothesis::default();
    hypothesis.hidden_successors.insert(handle, sampled_slot);

    reconcile_groups(
        &groups,
        &candidates,
        &mut hypothesis,
        |group, definition| {
            group.constraints.iter().all(|constraint| match constraint {
                IdentityConstraint::Known(known) => *known == definition,
                IdentityConstraint::Opaque(_) => false,
            })
        },
    )
    .expect("native hidden world has a matching slot");

    assert_eq!(
        hypothesis.hidden_successors.get(&handle),
        Some(&expected_slot)
    );
}
