//! Physical cards available from the selected game and its enclosing games.

use std::collections::BTreeSet;

use vizier_core::PlayerId;

use super::{CardComponentId, ComponentOwner, GameInstanceId, MagicState, StateValidationError};

impl MagicState {
    pub(crate) fn component_owner(&self, component: CardComponentId) -> Option<PlayerId> {
        match self.components.get(component)?.owner {
            ComponentOwner::Player(player) => Some(player),
            ComponentOwner::Binding(binding) => self
                .owner_bindings
                .get(binding)
                .filter(|binding| binding.retired_at.is_none())
                .map(|binding| binding.effective_owner),
        }
    }

    fn outside_game_scope(&self, game: GameInstanceId) -> impl Iterator<Item = GameInstanceId> {
        std::iter::successors(Some(game), |id| {
            self.instances
                .get(*id)?
                .parent
                .as_ref()
                .map(|parent| parent.game)
        })
        .take(self.instances.len())
    }

    /// Resolves an unbound card's actual pool, without relocating that pool to
    /// the child or making an unrelated game's cards available.
    pub(crate) fn outside_component_pool(
        &self,
        game: GameInstanceId,
        component: CardComponentId,
    ) -> Option<(GameInstanceId, PlayerId)> {
        let owner = self.component_owner(component)?;
        if self.components.get(component)?.current_object.is_some() {
            return None;
        }
        self.outside_game_scope(game).find_map(|id| {
            self.instances
                .get(id)?
                .players
                .get(&owner)?
                .outside_game
                .contains(&component)
                .then_some((id, owner))
        })
    }

    pub(crate) fn outside_game_components(
        &self,
        game: GameInstanceId,
        player: PlayerId,
    ) -> Result<Vec<CardComponentId>, StateValidationError> {
        let mut values = Vec::new();
        let mut seen = BTreeSet::new();
        for id in self.outside_game_scope(game) {
            let instance = self
                .instances
                .get(id)
                .ok_or(StateValidationError::InvalidPlayerState)?;
            if let Some(owner) = instance.players.get(&player) {
                for component in &owner.outside_game {
                    if self.outside_component_pool(id, *component) != Some((id, player)) {
                        return Err(StateValidationError::InvalidPlayerState);
                    }
                    if seen.insert(*component) {
                        values.push(*component);
                    }
                }
            }
            if id == game {
                continue;
            }
            for (_, object) in self.objects_in_game(id) {
                if let Some(card) = object.representation.card_like() {
                    for component in card.components() {
                        if self.component_owner(*component) == Some(player)
                            && seen.insert(*component)
                        {
                            values.push(*component);
                        }
                    }
                }
            }
        }
        Ok(values)
    }
}
