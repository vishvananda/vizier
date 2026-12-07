//! Validates rule placement evidence against a batch's actual insertion steps.

use super::{
    BTreeMap, LibraryEdge, LibraryPlacementOrder, MagicState, RegionOrder, RegionScope,
    ZoneChangeBatch, ZoneChangeError,
};

pub(super) fn validate(state: &MagicState, batch: &ZoneChangeBatch) -> Result<(), ZoneChangeError> {
    if !batch
        .transitions
        .iter()
        .any(|transition| transition.library_placement.is_some())
    {
        return Ok(());
    }
    let game = state
        .instances
        .get(batch.game)
        .ok_or(ZoneChangeError::CrossGameBatch)?;
    let mut sizes = BTreeMap::new();
    for transition in &batch.transitions {
        for successor in &transition.successors {
            let location = successor.to.location;
            if let std::collections::btree_map::Entry::Vacant(entry) =
                sizes.entry((successor.object.game, location))
            {
                let region = state
                    .instances
                    .get(successor.object.game)
                    .ok_or(ZoneChangeError::CrossGameBatch)?
                    .regions
                    .get(location.region)
                    .ok_or(ZoneChangeError::UnknownRegion)?;
                let count = match location.container {
                    None => region.loose_objects.len(),
                    Some(container) => region
                        .containers
                        .get(container)
                        .ok_or(ZoneChangeError::UnknownContainer)?
                        .objects
                        .len(),
                };
                entry.insert(count);
            }
        }
    }
    for transition in &batch.transitions {
        if let Some(size) = sizes.get_mut(&(transition.last_known.game, transition.from.location)) {
            *size = size
                .checked_sub(1)
                .ok_or(ZoneChangeError::InvalidPlacement)?;
        }
    }
    for transition in &batch.transitions {
        if let Some(evidence) = transition.library_placement {
            let [successor] = transition.successors.as_slice() else {
                return Err(ZoneChangeError::InvalidLibraryPlacementEvidence);
            };
            let region = game
                .regions
                .get(successor.to.location.region)
                .ok_or(ZoneChangeError::UnknownRegion)?;
            if successor.object.game != batch.game
                || successor.to.location.container.is_some()
                || region.kind != super::super::ZoneKind::Library
                || region.order != RegionOrder::TopAtEnd
                || !matches!(region.scope, RegionScope::Player(player) if game.players.contains_key(&player))
                || matches!(evidence.order, LibraryPlacementOrder::ChosenBy(player) if !game.players.contains_key(&player))
            {
                return Err(ZoneChangeError::InvalidLibraryPlacementEvidence);
            }
            let size = sizes
                .get(&(successor.object.game, successor.to.location))
                .ok_or(ZoneChangeError::UnknownRegion)?;
            let expected = match evidence.edge {
                LibraryEdge::Top => *size,
                LibraryEdge::Bottom => 0,
            };
            if usize::try_from(successor.to.index).ok() != Some(expected) {
                return Err(ZoneChangeError::InvalidLibraryPlacementEvidence);
            }
        }
        for successor in &transition.successors {
            let size = sizes
                .get_mut(&(successor.object.game, successor.to.location))
                .ok_or(ZoneChangeError::UnknownRegion)?;
            *size = size
                .checked_add(1)
                .ok_or(ZoneChangeError::InvalidPlacement)?;
        }
    }
    Ok(())
}
