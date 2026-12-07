//! Final inventory ownership of immutable main-deck physical components.

use std::collections::BTreeSet;

use vizier_content_magic::Layout;
use vizier_core::PlayerId;

use super::{AdventureCardOrigin, AdventureInventoryError, MagicEngine};
use crate::state::{ComponentOrigin, ComponentOwner, EndReason, MatchStatus, WinLossDraw};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureCardOwnership {
    pub origin: AdventureCardOrigin,
    pub owner: PlayerId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureTerminalOwnership {
    pub winners: Vec<PlayerId>,
    pub reason: EndReason,
    pub ownership: Vec<AdventureCardOwnership>,
    pub final_life: Vec<(PlayerId, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureOwnership {
    pub original_deck: Vec<AdventureCardOrigin>,
    pub terminal: Option<AdventureTerminalOwnership>,
}

impl MagicEngine {
    /// Reads original cards after all committed ownership and terminal ante effects.
    ///
    /// # Errors
    /// Rejects non-root/two-player topology, sideboards, subgame definitions,
    /// noncanonical original slots or missing/altered physical provenance.
    pub fn adventure_ownership(&self) -> Result<AdventureOwnership, AdventureInventoryError> {
        use AdventureInventoryError as Error;
        let initial_state = self.initial_state();
        if initial_state.instances.len() != 1 || self.state.instances.len() != 1 {
            return Err(Error::GameTopology);
        }
        let original_game = initial_state.root_instance();
        let players = self
            .state
            .root_instance()
            .players
            .keys()
            .copied()
            .collect::<BTreeSet<_>>();
        if players != BTreeSet::from([PlayerId(1), PlayerId(2)])
            || original_game
                .players
                .keys()
                .copied()
                .collect::<BTreeSet<_>>()
                != players
        {
            return Err(Error::Players);
        }
        if original_game
            .players
            .values()
            .any(|player| !player.outside_game.is_empty())
        {
            return Err(Error::OriginalPool);
        }
        let mut ownership = Vec::new();
        let mut slots = BTreeSet::new();
        for (id, original) in initial_state.components.iter() {
            if matches!(original.origin, ComponentOrigin::Scenario { .. }) {
                let current = self.state.components.get(id).ok_or(Error::Component)?;
                if current.origin != original.origin || current.definition != original.definition {
                    return Err(Error::ComponentOrigin);
                }
                continue;
            }
            let (ComponentOwner::Player(player), ComponentOrigin::Deck { seat, slot }) =
                (original.owner, original.origin)
            else {
                return Err(Error::ComponentOrigin);
            };
            if !players.contains(&player)
                || !initial_state
                    .participants
                    .seats
                    .iter()
                    .any(|value| value.seat == seat && value.player == player)
                || !slots.insert((player, slot))
            {
                return Err(Error::ComponentOrigin);
            }
            let definition = self
                .pack
                .get(original.definition)
                .ok_or(Error::Definition)?;
            if definition.layout != Layout::Normal
                || definition.faces.len() != 1
                || self
                    .pack
                    .abilities(original.definition)
                    .iter()
                    .any(|ability| ability.resolution_subgame.is_some())
            {
                return Err(Error::Definition);
            }
            let current = self.state.components.get(id).ok_or(Error::Component)?;
            if current.definition != original.definition || current.origin != original.origin {
                return Err(Error::Definition);
            }
            let owner = self
                .state
                .component_owner(id)
                .ok_or(Error::OwnershipEffect)?;
            if !players.contains(&owner) {
                return Err(Error::OwnershipEffect);
            }
            ownership.push(AdventureCardOwnership {
                origin: AdventureCardOrigin {
                    original_player: player,
                    deck_slot: slot,
                    definition: original.definition,
                },
                owner,
            });
        }
        for player in &players {
            let actual = slots
                .iter()
                .filter_map(|(owner, slot)| (owner == player).then_some(*slot))
                .collect::<Vec<_>>();
            if actual.is_empty()
                || actual.len() > 500
                || actual
                    .iter()
                    .enumerate()
                    .any(|(index, slot)| usize::try_from(*slot) != Ok(index))
            {
                return Err(Error::OriginalPool);
            }
        }
        // Created tokens/rule components are not physical campaign inventory.
        // An extra deck/outside-game/restart origin is not silently ignored.
        if self.state.components.iter().any(|(id, component)| {
            initial_state.components.get(id).is_none()
                && !matches!(component.origin, ComponentOrigin::CreatedByRule { .. })
        }) {
            return Err(Error::ComponentOrigin);
        }
        ownership.sort_by_key(|card| (card.origin.original_player, card.origin.deck_slot));
        let original_deck = ownership.iter().map(|card| card.origin.clone()).collect();
        let terminal = match self.state.status() {
            MatchStatus::InProgress => None,
            MatchStatus::Ended {
                outcomes, reason, ..
            } => {
                if outcomes.len() != 2
                    || outcomes
                        .iter()
                        .map(|value| value.player)
                        .collect::<BTreeSet<_>>()
                        != players
                {
                    return Err(Error::TerminalScope);
                }
                let winners = outcomes
                    .iter()
                    .filter_map(|value| (value.result == WinLossDraw::Win).then_some(value.player))
                    .collect::<Vec<_>>();
                if winners.len() > 1
                    || (winners.is_empty()
                        && outcomes
                            .iter()
                            .any(|value| value.result != WinLossDraw::Draw))
                {
                    return Err(Error::TerminalOutcomes);
                }
                Some(AdventureTerminalOwnership {
                    winners,
                    reason: *reason,
                    ownership,
                    final_life: players
                        .iter()
                        .map(|player| {
                            (
                                *player,
                                self.state.root_instance().players[player].life.get(),
                            )
                        })
                        .collect(),
                })
            }
        };
        Ok(AdventureOwnership {
            original_deck,
            terminal,
        })
    }
}
