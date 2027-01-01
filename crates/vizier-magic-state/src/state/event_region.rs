use vizier_core::{DeterministicRng, ObjectId};

use crate::state::{GameInstanceId, KnowledgeMask, MagicState, RegionId, RegionOrder, ZoneKind};

use super::{EventApplyError, RegionRandomSelectionEvent, RegionReorderEvent, RegionShuffleEvent};

pub(super) fn apply_region_shuffle(
    state: &mut MagicState,
    shuffle: &RegionShuffleEvent,
) -> Result<(), EventApplyError> {
    let region = state
        .instances
        .get(shuffle.game)
        .and_then(|game| game.regions.get(shuffle.region))
        .ok_or(EventApplyError::InvalidShuffle)?;
    if !matches!(region.kind, ZoneKind::Library | ZoneKind::Graveyard)
        || (region.kind == ZoneKind::Graveyard && !shuffle.excluded.is_empty())
        || region.order == RegionOrder::Unordered
        || region.loose_objects.as_slice() != shuffle.before.as_slice()
        || region.identity_epoch != shuffle.before_identity_epoch
        || shuffle.before_identity_epoch.checked_add(1) != Some(shuffle.after_identity_epoch)
        || state.rng != shuffle.rng_before
    {
        return Err(EventApplyError::InvalidShuffle);
    }
    let mut rng = DeterministicRng::from_snapshot(shuffle.rng_before);
    let mut expected = shuffle.before.clone();
    let mut recorded = shuffle.draws.iter();
    crate::state::region_shuffle::permute(&mut expected, &shuffle.excluded, &mut rng, |draw| {
        (recorded.next() == Some(&draw)).then_some(())
    })
    .ok_or(EventApplyError::InvalidShuffle)?;
    if recorded.next().is_some() || expected != shuffle.after || rng.snapshot() != shuffle.rng_after
    {
        return Err(EventApplyError::InvalidShuffle);
    }
    let region = state
        .instances
        .get_mut(shuffle.game)
        .and_then(|game| game.regions.get_mut(shuffle.region))
        .ok_or(EventApplyError::InvalidShuffle)?;
    region.loose_objects.replace_from_slice(&shuffle.after);
    region.identity_epoch = shuffle.after_identity_epoch;
    let shuffled = shuffle
        .before
        .iter()
        .copied()
        .filter(|object| shuffle.excluded.binary_search(object).is_err())
        .collect::<std::collections::BTreeSet<_>>();
    revoke_rotated_knowledge(
        state,
        shuffle.game,
        shuffle.region,
        &shuffled,
        &shuffle.excluded,
    );
    state.rng = shuffle.rng_after;
    Ok(())
}

pub(super) fn apply_region_reorder(
    state: &mut MagicState,
    reorder: &RegionReorderEvent,
) -> Result<(), EventApplyError> {
    let region = state
        .instances
        .get(reorder.game)
        .and_then(|game| game.regions.get(reorder.region))
        .ok_or(EventApplyError::InvalidReorder)?;
    let concealed = region.order == RegionOrder::Unordered
        && region.kind == ZoneKind::Exile
        && reorder.affected.iter().all(|id| {
            state
                .objects()
                .get(*id)
                .and_then(|object| object.representation.card_like())
                .is_some_and(|card| card.face.face_down.is_some())
        });
    let affected = reorder
        .affected
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let region = state
        .instances
        .get_mut(reorder.game)
        .and_then(|game| game.regions.get_mut(reorder.region))
        .ok_or(EventApplyError::InvalidReorder)?;
    vizier_engine::region_reorder::apply(
        region,
        vizier_engine::region_reorder::Reorder {
            before: &reorder.before,
            after: &reorder.after,
            affected: &reorder.affected,
            before_epoch: reorder.before_identity_epoch,
            after_epoch: reorder.after_identity_epoch,
        },
        if concealed {
            vizier_engine::region_reorder::ReorderPolicy::ConcealedUnordered
        } else {
            vizier_engine::region_reorder::ReorderPolicy::OrderedOnly
        },
    )
    .map_err(|_| EventApplyError::InvalidReorder)?;
    revoke_rotated_knowledge(state, reorder.game, reorder.region, &affected, &[]);
    Ok(())
}

/// Revokes knowledge invalidated by a region identity rotation: grants on the
/// moved objects, and region-level grants bound to the retired epoch. Container
/// grants keep their own container epoch and survive.
fn revoke_rotated_knowledge(
    state: &mut MagicState,
    game: GameInstanceId,
    region: RegionId,
    moved: &std::collections::BTreeSet<ObjectId>,
    excluded: &[ObjectId],
) {
    if let Some(game) = state.instances.get_mut(game) {
        for knowledge in game.knowledge.viewers.values_mut() {
            knowledge.object_grants.retain_mut(|grant| {
                if excluded.binary_search(&grant.object).is_ok() {
                    // Held-aside cards retain known identities. The old positions
                    // cannot identify them in the newly randomized library.
                    grant.facts.0 &= !(KnowledgeMask::POSITION.0 | KnowledgeMask::ORDER.0);
                }
                !moved.contains(&grant.object) && grant.facts.is_valid()
            });
            knowledge
                .region_grants
                .retain(|grant| grant.region != region || grant.container.is_some());
        }
    }
}

pub(super) fn apply_region_random_selection(
    state: &mut MagicState,
    selection: &RegionRandomSelectionEvent,
) -> Result<(), EventApplyError> {
    let region = state
        .instances
        .get(selection.game)
        .and_then(|game| game.regions.get(selection.region))
        .ok_or(EventApplyError::InvalidRandomSelection)?;
    let unique_candidates = selection
        .candidates
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if selection.candidates.is_empty()
        || unique_candidates.len() != selection.candidates.len()
        || selection
            .candidates
            .iter()
            .any(|candidate| !region.loose_objects.contains(candidate))
        || state.rng != selection.rng_before
        || selection.selected.is_empty()
        || selection.selected.len() != selection.draws.len()
        || selection.selected.len() > selection.candidates.len()
    {
        return Err(EventApplyError::InvalidRandomSelection);
    }
    let mut rng = DeterministicRng::from_snapshot(selection.rng_before);
    let mut remaining = selection.candidates.clone();
    let mut expected = Vec::with_capacity(selection.selected.len());
    for recorded in &selection.draws {
        let domain =
            u64::try_from(remaining.len()).map_err(|_| EventApplyError::InvalidRandomSelection)?;
        let draw = rng
            .uniform_index(domain)
            .map_err(|_| EventApplyError::InvalidRandomSelection)?;
        if draw != *recorded {
            return Err(EventApplyError::InvalidRandomSelection);
        }
        let index =
            usize::try_from(draw.result).map_err(|_| EventApplyError::InvalidRandomSelection)?;
        expected.push(remaining.swap_remove(index));
    }
    if expected != selection.selected || rng.snapshot() != selection.rng_after {
        return Err(EventApplyError::InvalidRandomSelection);
    }
    state.rng = selection.rng_after;
    Ok(())
}
