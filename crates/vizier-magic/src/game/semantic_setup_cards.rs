//! Physical card construction/removal for a newly owned authoring root.
use vizier_core::{ObjectId, PlayerId};

use super::{SemanticSetup, SemanticSetupError};
use crate::DefinitionId;
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectRole, RegionPlacement, ZoneChangeRequest,
};

impl SemanticSetup {
    pub(in crate::game) fn add_physical_card(
        &mut self,
        definition: DefinitionId,
        owner: PlayerId,
        location: ObjectLocation,
        role: ObjectRole,
        placement: RegionPlacement,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = (|| {
            if self.engine.state.components.len() >= crate::game::MAXIMUM_LIVE_ARENA_ENTRIES {
                return Err(SemanticSetupError::Limit);
            }
            self.engine
                .add_outside_game_cards(owner, &[definition])
                .map_err(|_| SemanticSetupError::Content)?;
            let component = *self
                .engine
                .player(owner)
                .and_then(|player| player.outside_game.last())
                .ok_or(SemanticSetupError::Content)?;
            let MagicEventKind::ObjectCreated { mut object, .. } =
                crate::game::outside_game_entry::create(
                    self.engine.card_pack(),
                    self.engine
                        .location(crate::state::ZoneKind::Hand, Some(owner)),
                    &self.engine.state,
                    component,
                )
                .map_err(|_| SemanticSetupError::Content)?
            else {
                return Err(SemanticSetupError::Content);
            };
            object.location = location;
            object.role = role;
            self.stage(vec![MagicEventKind::ObjectCreated { object, placement }])
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    /// Retain inactive physical identity/history, but omit the card from all
    /// playable zones and the wish pool. Removal is not a fictional exile.
    pub(in crate::game) fn remove_physical_card(
        &mut self,
        object: ObjectId,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = (|| {
            let components = self
                .engine
                .state
                .active_object(object)
                .and_then(|card| card.representation.card_like())
                .map(|card| card.components().to_vec())
                .ok_or(SemanticSetupError::Content)?;
            let event = self
                .engine
                .zone_batch(&[ZoneChangeRequest::retire(object)])
                .map_err(|_| SemanticSetupError::Content)?;
            self.stage(vec![MagicEventKind::ZoneChanged(event)])?;
            self.forget_outside_components(&components)?;
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    /// Remove construction-only historical components from the wish pool.
    pub(in crate::game) fn forget_outside_components(
        &mut self,
        components: &[crate::state::CardComponentId],
    ) -> Result<(), SemanticSetupError> {
        for &component in components {
            let (game, owner) = self
                .engine
                .state
                .outside_component_pool(self.engine.state.active_game_id(), component)
                .ok_or(SemanticSetupError::Content)?;
            self.engine
                .state
                .instances
                .get_mut(game)
                .and_then(|game| game.players.get_mut(&owner))
                .ok_or(SemanticSetupError::Content)?
                .outside_game
                .retain(|id| *id != component);
        }
        Ok(())
    }
}
