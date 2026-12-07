use super::*;
use crate::state::{TeamId, TeamTopology, TopologyDescriptor};

#[test]
fn snapshot_preserves_starting_resources_independently_of_current_life() {
    let base = new_state();
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 25_i64.into());
    topology.players[1].starting_life = 40_i64.into();
    topology.teams = vec![
        TeamTopology {
            team: TeamId(1),
            members: vec![PlayerId(1)],
            shared_life: Some(30_i64.into()),
        },
        TeamTopology {
            team: TeamId(2),
            members: vec![PlayerId(2)],
            shared_life: Some(40_i64.into()),
        },
    ];
    let mut state = EditableState(
        MagicState::new_match(base.header.clone(), &topology, base.rng)
            .unwrap()
            .serialization_record(),
    );
    let root = state.root_game;
    let game = state.instances.get_mut(root).unwrap();
    game.players.get_mut(&PlayerId(1)).unwrap().life = 3_i64.into();
    game.players.get_mut(&PlayerId(2)).unwrap().life = 7_i64.into();
    game.teams.get_mut(&TeamId(1)).unwrap().shared_life = Some(4_i64.into());
    assert_eq!(round_trip(&state), state);
    let loaded = round_trip(&state);
    let game = loaded.instances.get(root).unwrap();
    assert_eq!(game.players[&PlayerId(1)].starting_life.get(), 25);
    assert_eq!(game.players[&PlayerId(2)].starting_life.get(), 40);
    assert_eq!(
        game.teams[&TeamId(1)].starting_shared_life.unwrap().get(),
        30
    );
    for invalid in [0, -1] {
        let mut broken = state.clone();
        broken
            .instances
            .get_mut(root)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .starting_life = invalid.into();
        assert_wire_invalid(&broken);
        let mut broken = state.clone();
        broken
            .instances
            .get_mut(root)
            .unwrap()
            .teams
            .get_mut(&TeamId(1))
            .unwrap()
            .starting_shared_life = Some(invalid.into());
        assert_wire_invalid(&broken);
    }
    let mut missing = state.clone();
    missing
        .instances
        .get_mut(root)
        .unwrap()
        .teams
        .get_mut(&TeamId(1))
        .unwrap()
        .starting_shared_life = None;
    assert_wire_invalid(&missing);
    let mut changed = state.clone();
    changed
        .instances
        .get_mut(root)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .starting_life = 26_i64.into();
    assert_ne!(state.canonical_hash(), changed.canonical_hash());
    let mut changed = state.clone();
    changed
        .instances
        .get_mut(root)
        .unwrap()
        .teams
        .get_mut(&TeamId(1))
        .unwrap()
        .starting_shared_life = Some(31_i64.into());
    assert_ne!(state.canonical_hash(), changed.canonical_hash());
}
