//! A rules-created or outside-game object enters a hidden zone without a
//! zone-change predecessor. Never pair that entry with a library withdrawal.

use std::collections::{BTreeMap, BTreeSet};

use super::{KnowledgeChange, KnowledgeRecord, MagicEngine, RecipientStreamError};
use crate::state::{ObjectState, RegionId};
use vizier_core::PlayerId;

impl MagicEngine {
    pub(in crate::game) fn redact_created_knowledge(
        &self,
        viewer: PlayerId,
        object: &ObjectState,
        before: &BTreeMap<RegionId, u32>,
        touched_later: &BTreeSet<RegionId>,
        records: &mut Vec<KnowledgeRecord>,
    ) -> Result<(), RecipientStreamError> {
        let game = self.active_game();
        if object.game != game.id {
            return Err(RecipientStreamError::DifferentGame);
        }
        let region = object.location.region;
        let Some((owner, player)) = game
            .players
            .iter()
            .find(|(_, player)| player.regions.hand == region || player.regions.library == region)
        else {
            return Ok(());
        };
        if object.location.container.is_some() {
            return Err(RecipientStreamError::UnsupportedDomain);
        }
        let disclosed = self.recipient_definition(viewer, object.id);
        if region == player.regions.hand {
            records.push(KnowledgeRecord::Hand {
                owner: *owner,
                change: KnowledgeChange::Enter { disclosed },
                library: None,
            });
        } else {
            // Validate the insertion against event-time topology without
            // publishing its private position. The legacy post-batch source
            // cannot validate this after another event touched the library.
            if touched_later.contains(&region) {
                return Err(RecipientStreamError::UnsupportedDomain);
            }
            let size = before
                .get(&region)
                .copied()
                .ok_or(RecipientStreamError::UnsupportedDomain)?;
            let objects = &game
                .regions
                .get(region)
                .ok_or(RecipientStreamError::UnsupportedDomain)?
                .loose_objects;
            if u32::try_from(objects.len()).ok() != size.checked_add(1) {
                return Err(RecipientStreamError::UnsupportedDomain);
            }
            let index = objects
                .iter()
                .position(|id| *id == object.id)
                .and_then(|index| u32::try_from(index).ok())
                .ok_or(RecipientStreamError::UnsupportedDomain)?;
            size.checked_sub(index)
                .ok_or(RecipientStreamError::UnsupportedDomain)?;
            records.push(KnowledgeRecord::Library {
                owner: *owner,
                change: KnowledgeChange::InsertUnpositioned { disclosed },
            });
        }
        Ok(())
    }
}
