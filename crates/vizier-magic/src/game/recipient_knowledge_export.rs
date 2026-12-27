//! Fresh recipient knowledge of every library and hand, exported from the
//! current state: counts, the cards this recipient sees or holds a grant for,
//! and library positions they hold a grant for. Earlier observations survive
//! only while a current right still shows them. An in-flight decision's
//! transient inspection belongs to that decision, not to this memory.
use std::collections::BTreeMap;

use super::{MagicEngine, RecipientStreamError};
use crate::SemanticLocation;
use crate::recipient::ObservationCursor;
use crate::recipient::knowledge::{ZoneKnowledge, ZoneKnowledgeRecord};
use crate::recipient::knowledge_batch::{MemoryCompleteness, RecipientKnowledge};
use crate::state::{KnowledgeMask, RegionId, ZoneKind};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

impl MagicEngine {
    /// Exports a conservative information state for this recipient at the
    /// stream position `cursor` names. `location` binds each player's library
    /// and hand to the stream's locations. Memory is complete before the first
    /// committed batch and absent after it, even if a search dropped its journal.
    /// # Errors
    /// Rejects nonparticipants, unbound or contained zones and zones beyond
    /// the knowledge bound.
    pub fn recipient_knowledge_export(
        &self,
        viewer: PlayerId,
        cursor: ObservationCursor,
        mut location: impl FnMut(PlayerId, ZoneKind) -> Option<SemanticLocation>,
    ) -> Result<RecipientKnowledge, RecipientStreamError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientStreamError::InvalidRecipient);
        }
        let mut zones = Vec::new();
        for (player, state) in &game.players {
            let mut zone = |kind, region| {
                let bound = location(*player, kind)
                    .filter(|bound| bound.container.is_none())
                    .ok_or(RecipientStreamError::UnsupportedDomain)?;
                self.exported_zone(viewer, region, bound, kind == ZoneKind::Library)
            };
            let library = zone(ZoneKind::Library, state.regions.library)?;
            let hand = zone(ZoneKind::Hand, state.regions.hand)?;
            zones.push((*player, library, hand));
        }
        // Before any batch there is nothing the recipient could have missed.
        let memory = if self.had_committed_batch {
            MemoryCompleteness::Absent
        } else {
            MemoryCompleteness::Complete
        };
        Ok(RecipientKnowledge::from_zones(cursor, memory, zones))
    }

    /// Each player's hidden cards this recipient currently has a right to
    /// see, apart from an in-flight decision's transient inspection. The
    /// recipient's own hand needs no right.
    /// # Errors
    /// Rejects nonparticipants and contained zones.
    pub fn recipient_hidden_rights(
        &self,
        viewer: PlayerId,
    ) -> Result<BTreeMap<PlayerId, crate::SemanticHiddenRights>, RecipientStreamError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientStreamError::InvalidRecipient);
        }
        let mut rights = BTreeMap::new();
        for (player, state) in &game.players {
            let mut hidden = crate::SemanticHiddenRights::default();
            let library = self.exported_zone(
                viewer,
                state.regions.library,
                SemanticLocation {
                    region: crate::SemanticRegionHandle(1),
                    container: None,
                },
                true,
            )?;
            let record = library.record();
            hidden.library_positions.clone_from(&record.positions);
            hidden.library_members.clone_from(&record.minimum);
            for card in record.positions.values() {
                let count = hidden
                    .library_members
                    .get_mut(card)
                    .ok_or(RecipientStreamError::UnsupportedDomain)?;
                *count -= 1;
            }
            hidden.library_members.retain(|_, count| *count > 0);
            if !self.viewer_controls_player(viewer, *player) {
                let hand = self.exported_zone(
                    viewer,
                    state.regions.hand,
                    SemanticLocation {
                        region: crate::SemanticRegionHandle(2),
                        container: None,
                    },
                    false,
                )?;
                hidden.hand_members.clone_from(&hand.record().minimum);
            }
            rights.insert(*player, hidden);
        }
        Ok(rights)
    }

    /// One zone's count, the cards this recipient knows in it and, for a
    /// library, the positions from the top they were granted.
    fn exported_zone(
        &self,
        viewer: PlayerId,
        region: RegionId,
        location: SemanticLocation,
        ordered: bool,
    ) -> Result<ZoneKnowledge, RecipientStreamError> {
        let region = self
            .active_game()
            .regions
            .get(region)
            .filter(|region| region.containers.is_empty())
            .ok_or(RecipientStreamError::UnsupportedDomain)?;
        // A token that returned to a hand is no card of it, as in the view.
        let count = if region.kind == ZoneKind::Hand {
            self.cards_among(&region.loose_objects)
        } else {
            u32::try_from(region.loose_objects.len())
                .map_err(|_| RecipientStreamError::UnsupportedDomain)?
        };
        let mut minimum = BTreeMap::<CardDefId, u32>::new();
        let mut positions = BTreeMap::new();
        for (index, object, definition) in self.retained_region_definitions(viewer, region.id) {
            *minimum.entry(definition).or_default() += 1;
            if ordered
                && (self
                    .rules_query()
                    .object_knowledge(viewer, object)
                    .contains(KnowledgeMask::POSITION)
                    || super::projection::library_position_visible_by_policy(region, viewer, index))
            {
                // Libraries keep their top at the end.
                let index =
                    u32::try_from(index).map_err(|_| RecipientStreamError::UnsupportedDomain)?;
                positions.insert(count - 1 - index, definition);
            }
        }
        ZoneKnowledge::restore(ZoneKnowledgeRecord {
            location,
            count,
            minimum,
            positions,
            withdrawn: 0,
        })
        .map_err(|_| RecipientStreamError::UnsupportedDomain)
    }
}
