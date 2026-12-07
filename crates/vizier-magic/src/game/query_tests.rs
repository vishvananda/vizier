use std::collections::BTreeSet;

use vizier_core::{CheckedI64, DeterministicRng, Hash256, MatchId, PlayerId};

use super::players_are_opponents;
use crate::state::{
    MagicState, MatchHeader, PlayerTopology, SeatId, TeamId, TeamTopology, TopologyDescriptor,
    ZoneKind,
};

#[test]
fn opponents_are_derived_from_team_topology() {
    let match_id = MatchId(*b"opponent-team-01");
    let rng = DeterministicRng::new(match_id, [41; 32], 0).snapshot();
    let topology = TopologyDescriptor {
        players: (0..4)
            .map(|index| PlayerTopology {
                seat: SeatId(index),
                player: PlayerId(index + 1),
                starting_life: CheckedI64::new(20),
            })
            .collect(),
        teams: vec![
            TeamTopology {
                team: TeamId(1),
                members: vec![PlayerId(1), PlayerId(3)],
                shared_life: None,
            },
            TeamTopology {
                team: TeamId(2),
                members: vec![PlayerId(2), PlayerId(4)],
                shared_life: None,
            },
        ],
        active_player: PlayerId(1),
        enabled_shared_zones: BTreeSet::from([ZoneKind::Battlefield]),
    };
    let state = MagicState::new_match(
        MatchHeader::standard(
            match_id,
            Hash256([1; 32]),
            Hash256([2; 32]),
            rng.algorithm(),
        ),
        &topology,
        rng,
    )
    .expect("team state");

    assert!(!players_are_opponents(&state, PlayerId(1), PlayerId(1)));
    assert!(!players_are_opponents(&state, PlayerId(1), PlayerId(3)));
    assert!(players_are_opponents(&state, PlayerId(1), PlayerId(2)));
    assert!(players_are_opponents(&state, PlayerId(3), PlayerId(4)));
}
