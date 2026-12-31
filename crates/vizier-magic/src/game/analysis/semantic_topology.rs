//! Public free-for-all seats and turn ring, independent of player-id order.
use std::collections::BTreeSet;

use crate::state::{ParticipantState, PlayerTopology, TopologyDescriptor, ZoneKind};
use crate::{MagicEngine, SemanticReferenceGraph, SimulationError};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTopology {
    /// Only participants in the active game, in canonical seat order.
    pub participants: ParticipantState,
    /// Rules-significant turn order, including departed participants.
    pub player_ring: Vec<PlayerId>,
}

pub(super) fn export(engine: &MagicEngine) -> Result<SemanticTopology, SimulationError> {
    let game = engine.active_game();
    if !game.teams.is_empty() || !game.team_ring.is_empty() {
        // Team life, participation and turn rules need their own public owner.
        return Err(SimulationError::UnsupportedProfile);
    }
    if game.players.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || game.player_ring.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.state.participants.seats.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(SimulationError::WorkBudget);
    }
    Ok(SemanticTopology {
        participants: ParticipantState {
            seats: engine
                .state
                .participants
                .seats
                .iter()
                .filter(|seat| game.players.contains_key(&seat.player))
                .copied()
                .collect(),
        },
        player_ring: game.player_ring.to_vec(),
    })
}

impl SemanticReferenceGraph {
    /// Validate the complete bounded free-for-all roster before construction.
    ///
    /// # Errors
    /// Rejects missing, duplicate or foreign participants and invalid seats.
    pub fn validate_topology(&self) -> Result<(), SimulationError> {
        let count = self.players.len();
        let seats = &self.topology.participants.seats;
        let ring = &self.topology.player_ring;
        if count > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || seats.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || ring.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        {
            return Err(SimulationError::WorkBudget);
        }
        let ids = self
            .players
            .iter()
            .map(|player| player.id)
            .collect::<BTreeSet<_>>();
        if count < 2
            || ids.len() != count
            || self.players.windows(2).any(|pair| pair[0].id >= pair[1].id)
            || seats.len() != count
            || ring.len() != count
            || seats.windows(2).any(|pair| pair[0].seat >= pair[1].seat)
            || seats
                .iter()
                .map(|seat| seat.player)
                .collect::<BTreeSet<_>>()
                != ids
            || ring.iter().copied().collect::<BTreeSet<_>>() != ids
            || !ids.contains(&self.viewer)
            || !ids.contains(&self.turn.player.id())
            || !ids.contains(&self.turn.normal_turn_player)
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }
}

pub(in crate::game::analysis) fn descriptor(graph: &SemanticReferenceGraph) -> TopologyDescriptor {
    TopologyDescriptor {
        players: graph
            .topology
            .player_ring
            .iter()
            .map(|id| {
                let seat = graph
                    .topology
                    .participants
                    .seats
                    .iter()
                    .find(|seat| seat.player == *id)
                    .expect("validated topology seat");
                let row = graph
                    .players
                    .iter()
                    .find(|player| player.id == *id)
                    .expect("validated topology player");
                PlayerTopology {
                    seat: seat.seat,
                    player: *id,
                    starting_life: row.starting_life,
                }
            })
            .collect(),
        teams: Vec::new(),
        active_player: graph.turn.player.id(),
        enabled_shared_zones: [ZoneKind::Battlefield, ZoneKind::Exile, ZoneKind::Command]
            .into_iter()
            .chain(graph.ante_enabled().then_some(ZoneKind::Ante))
            .collect(),
    }
}
