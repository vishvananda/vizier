//! Preserves public insertion shape without revealing a concealed chosen order.

use super::{
    BTreeMap, KnowledgeChange, MagicEngine, ObservedLibraryMove, PlayerId, RecipientLibraryError,
    RegionId, ZoneChangeBatch,
};
use crate::state::{LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder};
use vizier_content_magic::CardDefId;

#[derive(Clone, Copy)]
struct Insertion {
    evidence: Option<LibraryPlacementEvidence>,
    disclosed: Option<CardDefId>,
    position: u32,
}

pub(super) fn observe(
    engine: &MagicEngine,
    viewer: PlayerId,
    batch: &ZoneChangeBatch,
    sizes: &BTreeMap<RegionId, u32>,
    owners: &BTreeMap<RegionId, PlayerId>,
    departures: &BTreeMap<vizier_core::ObjectId, CardDefId>,
) -> Result<Vec<ObservedLibraryMove>, RecipientLibraryError> {
    let mut sizes = sizes.clone();
    let mut groups = BTreeMap::<PlayerId, Vec<Insertion>>::new();
    for transition in &batch.transitions {
        for successor in &transition.successors {
            let region = successor.to.location.region;
            let Some(owner) = owners.get(&region).copied() else {
                continue;
            };
            if successor.to.location.container.is_some() {
                return Err(RecipientLibraryError::UnsupportedDomain);
            }
            let size = sizes
                .get_mut(&region)
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
            let position = size
                .checked_sub(successor.to.index)
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
            if let Some(evidence) = transition.library_placement {
                let expected = match evidence.edge {
                    LibraryEdge::Top => 0,
                    LibraryEdge::Bottom => *size,
                };
                if position != expected || transition.successors.len() != 1 {
                    return Err(RecipientLibraryError::UnsupportedDomain);
                }
            }
            *size = size
                .checked_add(1)
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
            groups.entry(owner).or_default().push(Insertion {
                evidence: transition.library_placement,
                disclosed: departures
                    .get(&transition.old_object)
                    .copied()
                    .or_else(|| engine.retained_definition(viewer, &transition.last_known)),
                position,
            });
        }
    }
    let mut result = Vec::new();
    for (owner, insertions) in groups {
        result.extend(
            redact(engine, viewer, insertions)
                .into_iter()
                .map(|change| ObservedLibraryMove { owner, change }),
        );
    }
    Ok(result)
}

fn redact(
    engine: &MagicEngine,
    viewer: PlayerId,
    mut insertions: Vec<Insertion>,
) -> Vec<KnowledgeChange> {
    let evidence = insertions[0].evidence;
    // A mixed or unannotated group supplies no complete public order/shape.
    // Canonical membership-only output must not retain private interleaving.
    let Some(evidence) = evidence.filter(|evidence| {
        insertions
            .iter()
            .all(|entry| entry.evidence == Some(*evidence))
    }) else {
        insertions.sort_by_key(|entry| entry.disclosed);
        return insertions
            .into_iter()
            .map(|entry| KnowledgeChange::InsertUnpositioned {
                disclosed: entry.disclosed,
            })
            .collect();
    };
    let ordered = match evidence.order {
        LibraryPlacementOrder::Public => true,
        LibraryPlacementOrder::ChosenBy(player) => engine.viewer_controls_player(viewer, player),
    };
    let mut result = Vec::new();
    let mut members = BTreeMap::<CardDefId, u32>::new();
    for entry in insertions {
        result.push(KnowledgeChange::Insert {
            position: entry.position,
            disclosed: ordered.then_some(entry.disclosed).flatten(),
        });
        if !ordered && let Some(definition) = entry.disclosed {
            *members.entry(definition).or_default() += 1;
        }
    }
    result.extend(
        members
            .into_iter()
            .map(|(definition, count)| KnowledgeChange::InsertedMembers { definition, count }),
    );
    result
}
