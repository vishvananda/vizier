//! Public topology uses production participant encoding, with a bounded ring.
use super::{Wired, proto};
use vizier_core::PlayerId;
use vizier_magic::SemanticTopology;

pub(super) fn validation_error(error: vizier_magic::SimulationError) -> super::WireError {
    super::WireError::new(
        if error == vizier_magic::SimulationError::WorkBudget {
            super::WireErrorKind::CollectionTooLarge
        } else {
            super::WireErrorKind::InvalidDomain
        },
        "graph.topology",
    )
}

pub(super) fn check_size(message: &proto::ReferenceGraph) -> Wired<()> {
    let maximum = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;
    if message.players.len() > maximum
        || message.topology.as_ref().is_some_and(|topology| {
            topology.player_ring.len() > maximum
                || topology
                    .participants
                    .as_ref()
                    .is_some_and(|value| value.seats.len() > maximum)
        })
    {
        return Err(validation_error(vizier_magic::SimulationError::WorkBudget));
    }
    Ok(())
}

pub(super) fn encode(graph: &vizier_magic::SemanticReferenceGraph) -> Wired<proto::Topology> {
    graph.validate_topology().map_err(validation_error)?;
    let value = &graph.topology;
    Ok(proto::Topology {
        participants: Some(super::super::state::encode_participants(
            &value.participants,
        )),
        player_ring: value.player_ring.iter().map(|player| player.0).collect(),
    })
}

pub(super) fn decode(value: proto::Topology) -> Wired<SemanticTopology> {
    if value.player_ring.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || value.participants.as_ref().is_some_and(|participants| {
            participants.seats.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        })
    {
        return Err(super::super::WireError::new(
            super::super::WireErrorKind::CollectionTooLarge,
            "graph.topology.player_ring",
        ));
    }
    Ok(SemanticTopology {
        participants: super::super::state::decode_participants(super::required(
            value.participants,
            "graph.topology.participants",
        )?)?,
        player_ring: value.player_ring.into_iter().map(PlayerId).collect(),
    })
}
