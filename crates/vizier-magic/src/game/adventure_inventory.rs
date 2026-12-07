//! Bounded original-component inventory facts for local adventure settlement.

use std::collections::BTreeSet;

use vizier_content_magic::{CardDefId, Layout};
use vizier_core::PlayerId;

use super::MagicEngine;
use crate::state::{
    CardSubstrate, ComponentArrangement, ComponentOrigin, ComponentOwner, EndReason, MatchStatus,
    RegionScope, WinLossDraw, ZoneKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdventureInventoryError {
    AnteRequired,
    Component,
    ComponentOrigin,
    Definition,
    GameTopology,
    OpeningStakes,
    OriginalPool,
    OwnershipEffect,
    Players,
    Stake,
    StakeComponent,
    StakeOrigin,
    StakePlayers,
    StakeSubstrate,
    TerminalOutcomes,
    TerminalScope,
}

impl AdventureInventoryError {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::AnteRequired => "adventure_ante_required",
            Self::Component => "adventure_component",
            Self::ComponentOrigin => "adventure_component_origin",
            Self::Definition => "adventure_definition",
            Self::GameTopology => "adventure_game_topology",
            Self::OpeningStakes => "adventure_opening_stakes",
            Self::OriginalPool => "adventure_original_pool",
            Self::OwnershipEffect => "adventure_ownership_effect",
            Self::Players => "adventure_players",
            Self::Stake => "adventure_stake",
            Self::StakeComponent => "adventure_stake_component",
            Self::StakeOrigin => "adventure_stake_origin",
            Self::StakePlayers => "adventure_stake_players",
            Self::StakeSubstrate => "adventure_stake_substrate",
            Self::TerminalOutcomes => "adventure_terminal_outcomes",
            Self::TerminalScope => "adventure_terminal_scope",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureCardOrigin {
    pub original_player: PlayerId,
    pub deck_slot: u32,
    pub definition: CardDefId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureTerminalInventory {
    pub winners: Vec<PlayerId>,
    pub reason: EndReason,
    pub stakes: Vec<AdventureCardOrigin>,
}

/// The full original deck remains private to the trusted host boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdventureInventory {
    pub original_deck: Vec<AdventureCardOrigin>,
    pub terminal: Option<AdventureTerminalInventory>,
}

impl MagicEngine {
    /// Validates the complete immutable pool before exposing opening ante facts.
    ///
    /// # Errors
    /// Rejects anything beyond two-player, main-deck-only basic lands and
    /// vanilla creatures, with one original opening stake per player.
    pub fn adventure_inventory(&self) -> Result<AdventureInventory, AdventureInventoryError> {
        let initial_state = self.initial_state();
        if initial_state.instances.len() != 1 || self.state.instances.len() != 1 {
            return Err(AdventureInventoryError::GameTopology);
        }
        let game = self.state.root_instance();
        let players = game.players.keys().copied().collect::<BTreeSet<_>>();
        if players.len() != 2 || initial_state.root_instance().players.len() != 2 {
            return Err(AdventureInventoryError::Players);
        }
        if initial_state
            .root_instance()
            .players
            .values()
            .any(|player| !player.outside_game.is_empty())
            || initial_state.components.len() != self.state.components.len()
        {
            return Err(AdventureInventoryError::OriginalPool);
        }
        let mut original_deck = Vec::new();
        for (id, original) in initial_state.components.iter() {
            let (ComponentOwner::Player(player), ComponentOrigin::Deck { slot, .. }) =
                (original.owner, original.origin)
            else {
                return Err(AdventureInventoryError::ComponentOrigin);
            };
            let current = self
                .state
                .components
                .get(id)
                .ok_or(AdventureInventoryError::Component)?;
            if !players.contains(&player)
                || current.definition != original.definition
                || current.origin != original.origin
                || !self.adventure_definition(original.definition)
            {
                return Err(AdventureInventoryError::Definition);
            }
            original_deck.push(AdventureCardOrigin {
                original_player: player,
                deck_slot: slot,
                definition: original.definition,
            });
        }
        let ante = game
            .regions
            .iter()
            .find_map(|(_, region)| {
                (region.kind == ZoneKind::Ante && region.scope == RegionScope::Shared)
                    .then_some(region)
            })
            .ok_or(AdventureInventoryError::AnteRequired)?;
        if ante.loose_objects.len() != 2 || !ante.containers.is_empty() {
            return Err(AdventureInventoryError::OpeningStakes);
        }
        let mut stakes = Vec::new();
        let mut stake_components = BTreeSet::new();
        for object in &ante.loose_objects {
            let card = self
                .state
                .objects()
                .get(*object)
                .and_then(|object| object.representation.card_like())
                .ok_or(AdventureInventoryError::Stake)?;
            let CardSubstrate::Components {
                components,
                arrangement: ComponentArrangement::Single { component },
                ..
            } = &card.substrate
            else {
                return Err(AdventureInventoryError::StakeSubstrate);
            };
            if components.len() != 1 || !stake_components.insert(*component) {
                return Err(AdventureInventoryError::StakeComponent);
            }
            let original = initial_state
                .components
                .get(*component)
                .ok_or(AdventureInventoryError::StakeOrigin)?;
            let (ComponentOwner::Player(player), ComponentOrigin::Deck { slot, .. }) =
                (original.owner, original.origin)
            else {
                return Err(AdventureInventoryError::StakeOrigin);
            };
            stakes.push(AdventureCardOrigin {
                original_player: player,
                deck_slot: slot,
                definition: original.definition,
            });
        }
        stakes.sort_by_key(|stake| stake.original_player);
        if stakes
            .iter()
            .map(|stake| stake.original_player)
            .collect::<BTreeSet<_>>()
            != players
        {
            return Err(AdventureInventoryError::StakePlayers);
        }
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
                    || !matches!(
                        reason,
                        EndReason::LifeTotal | EndReason::EmptyLibrary | EndReason::Concession
                    )
                {
                    return Err(AdventureInventoryError::TerminalScope);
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
                    return Err(AdventureInventoryError::TerminalOutcomes);
                }
                Some(AdventureTerminalInventory {
                    winners,
                    reason: *reason,
                    stakes,
                })
            }
        };
        // No ownership effect exists in the accepted pool; only the production
        // terminal ante award may change an original component's owner.
        let winner = terminal
            .as_ref()
            .and_then(|result| result.winners.first())
            .copied();
        for (id, original) in initial_state.components.iter() {
            let expected = if stake_components.contains(&id) {
                winner.map_or(original.owner, ComponentOwner::Player)
            } else {
                original.owner
            };
            if self
                .state
                .components
                .get(id)
                .is_none_or(|current| current.owner != expected)
            {
                return Err(AdventureInventoryError::OwnershipEffect);
            }
        }
        Ok(AdventureInventory {
            original_deck,
            terminal,
        })
    }

    fn adventure_definition(&self, id: CardDefId) -> bool {
        let Some(definition) = self.pack.get(id) else {
            return false;
        };
        let Some(face) = self.pack.default_face(id) else {
            return false;
        };
        if definition.layout != Layout::Normal
            || definition.faces.len() != 1
            || !definition.keywords.is_empty()
            || !definition.deck_restrictions.is_empty()
            || !definition.casting_restrictions.is_empty()
            || face.type_line.card_types.len() != 1
        {
            return false;
        }
        (self.pack.is_land(id)
            && self.pack.has_supertype(id, "Basic")
            && super::pool_mechanics::basic_mana_only(&self.pack, id))
            || (self.pack.is_creature(id)
                && face.abilities.is_empty()
                && self.pack.base_power_toughness(id).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{MagicEventKind, RuleTag, RulesSource};
    use crate::{CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    fn meta(engine: &MagicEngine, player: PlayerId, sequence: u64) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(sequence),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision(),
            origin: CommandOrigin::Player,
        }
    }

    #[test]
    fn simultaneous_production_loss_returns_both_original_stakes() {
        let pack = CardPack::from_artifact(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cardpacks/supported-playtest.vzc"
        )))
        .expect("pack");
        assert_both_original_stakes_returned(pack);
    }

    #[test]
    fn catalog_expansion_preserves_named_stake_fixture() {
        let plains = r#"{"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","layout":"normal","type_line":"Basic Land — Plains"}"#;
        let extra = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Expansion Marker","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Add {W}."}"#;
        let original = CardPack::from_json_lines(plains).expect("basic land pack");
        let expanded =
            CardPack::from_json_lines(&format!("{extra}\n{plains}")).expect("expanded catalog");
        let old_id = original.id_for_name("Plains").expect("original Plains");
        let new_id = expanded.id_for_name("Plains").expect("expanded Plains");
        assert_ne!(old_id, new_id, "the added definition must shift the index");
        assert!(!expanded.is_land(old_id), "the old index is not a land");
        assert_both_original_stakes_returned(original);
        assert_both_original_stakes_returned(expanded);
    }

    fn assert_both_original_stakes_returned(pack: CardPack) {
        let land = pack.id_for_name("Plains").expect("basic Plains definition");
        let mut engine = MagicEngine::new_shuffled_ante_match(
            MatchId([42; 16]),
            [43; 32],
            pack,
            [(PlayerId(1), vec![land; 40]), (PlayerId(2), vec![land; 40])],
            7,
        )
        .expect("setup");
        for player in [PlayerId(1), PlayerId(2)] {
            assert!(matches!(
                engine.submit(meta(&engine, player, 1), MagicCommand::KeepOpeningHand),
                MagicOutcome::Committed(_)
            ));
        }
        // A simultaneous lethal rules boundary exercises production draw and
        // ownership reducers without admitting damage spells to this pool.
        let changes = [PlayerId(1), PlayerId(2)]
            .map(|player| MagicEventKind::LifeChanged {
                game: engine.state.root_game,
                player,
                before: engine.player(player).expect("player").life,
                after: 0_i64.into(),
            })
            .to_vec();
        let outcome = engine.commit_with_state_based(
            meta(&engine, PlayerId(1), 2),
            RulesSource::Rule(RuleTag(704)),
            changes,
            PlayerId(1),
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let result = engine
            .adventure_inventory()
            .expect("valid inventory")
            .terminal
            .expect("draw");
        assert!(result.winners.is_empty());
        assert_eq!(result.reason, EndReason::LifeTotal);
        assert!(result.stakes.iter().all(|stake| stake.definition == land));
        assert_eq!(
            result
                .stakes
                .iter()
                .map(|stake| stake.original_player)
                .collect::<Vec<_>>(),
            [PlayerId(1), PlayerId(2)]
        );
        let ownership = engine
            .adventure_ownership()
            .expect("original inventory")
            .terminal
            .expect("draw");
        assert!(ownership.winners.is_empty());
        assert_eq!(ownership.ownership.len(), 80);
        assert!(
            ownership
                .ownership
                .iter()
                .all(|card| card.origin.original_player == card.owner)
        );
    }
}
