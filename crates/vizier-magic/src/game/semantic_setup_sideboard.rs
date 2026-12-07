//! Private root construction for a player's outside-game physical card pool.
use std::collections::BTreeSet;

use vizier_core::PlayerId;

use super::SemanticSetup;
use crate::game::{EditorSideboardCard, PositionEditError};

impl SemanticSetup {
    pub(in crate::game) fn edit_sideboard(
        &mut self,
        player: PlayerId,
        cards: &[EditorSideboardCard],
    ) -> Result<(), PositionEditError> {
        if self.failed {
            return Err(PositionEditError::InvalidPosition);
        }
        let result = self.edit_sideboard_checked(player, cards);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn edit_sideboard_checked(
        &mut self,
        player: PlayerId,
        cards: &[EditorSideboardCard],
    ) -> Result<(), PositionEditError> {
        if cards.len() > 500 {
            return Err(PositionEditError::Bounds);
        }
        let prior = &self
            .engine
            .player(player)
            .ok_or(PositionEditError::MissingPlayer)?
            .outside_game;
        let mut retained = BTreeSet::new();
        let mut additions = Vec::new();
        for card in cards {
            match *card {
                EditorSideboardCard::Keep(component) => {
                    if !prior.contains(&component) || !retained.insert(component) {
                        return Err(PositionEditError::InvalidSideboard);
                    }
                }
                EditorSideboardCard::Add(definition) => {
                    if self.engine.pack.get(definition).is_none() {
                        return Err(PositionEditError::MissingDefinition);
                    }
                    additions.push(definition);
                }
            }
        }
        if self
            .engine
            .state
            .components
            .len()
            .saturating_add(additions.len())
            > crate::game::MAXIMUM_LIVE_ARENA_ENTRIES
        {
            return Err(PositionEditError::Bounds);
        }
        let removed = prior.len() - retained.len();
        if removed == 0 && additions.is_empty() {
            return Ok(());
        }
        // This edits an owned construction root, not an event in a running
        // match. Account for each pool change in the semantic setup budget.
        self.reserve_timestamps(removed + additions.len())
            .map_err(|_| PositionEditError::Bounds)?;
        self.engine
            .state
            .instances
            .get_mut(self.engine.state.active_game_id())
            .and_then(|game| game.players.get_mut(&player))
            .ok_or(PositionEditError::MissingPlayer)?
            .outside_game
            .retain(|component| retained.contains(component));
        // Removed components keep their inactive identity and history. Retained
        // components keep all designations and their original pool ordering.
        self.engine
            .add_outside_game_cards(player, &additions)
            .map_err(|_| PositionEditError::InvalidSideboard)
    }
}
