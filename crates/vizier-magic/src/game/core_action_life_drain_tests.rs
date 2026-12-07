use super::plan;
use crate::CardPack;
use crate::game::MagicEngine;
use crate::state::{
    MagicEventKind, PlayerTopology, SeatId, TeamId, TeamTopology, TopologyDescriptor, ZoneKind,
};
use vizier_core::{CheckedI64, MatchId, PlayerId};

pub(crate) fn drain_uses_opponents_and_prior_totals_without_clamping_negative_life() {
    vizier_engine_testkit::life_drain::check_life_drain_contract();
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-0000000e0102","name":"Generic Tithe Fixture","layout":"normal","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#).unwrap();
    let topology = TopologyDescriptor {
        players: (0..4)
            .map(|index| PlayerTopology {
                seat: SeatId(index),
                player: PlayerId(index + 1),
                starting_life: CheckedI64::new(if index == 1 { 1 } else { 20 }),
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
        enabled_shared_zones: [ZoneKind::Battlefield].into_iter().collect(),
    };
    let engine = MagicEngine::new_with_topology(
        MatchId(*b"extort-drain-001"),
        [101; 32],
        pack,
        &topology,
        (1..=4).map(|id| (PlayerId(id), Vec::new())).collect(),
        0,
    )
    .unwrap();
    let mut events = Vec::new();
    crate::game::trigger_effect::push_life_change(
        engine.rules_query(),
        &mut events,
        PlayerId(2),
        -1,
    )
    .unwrap();
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    plan(engine.rules_query(), &players, PlayerId(1), 1, &mut events).unwrap();
    plan(engine.rules_query(), &players, PlayerId(1), 1, &mut events).unwrap();
    let totals: Vec<_> = events
        .iter()
        .map(|event| match event {
            MagicEventKind::LifeChanged {
                player,
                before,
                after,
                ..
            } => (*player, before.get(), after.get()),
            _ => panic!("life drain must emit life changes"),
        })
        .collect();
    assert_eq!(
        totals,
        [
            (PlayerId(2), 1, 0),
            (PlayerId(2), 0, -1),
            (PlayerId(4), 20, 19),
            (PlayerId(1), 20, 22),
            (PlayerId(2), -1, -2),
            (PlayerId(4), 19, 18),
            (PlayerId(1), 22, 24)
        ]
    );
    let mut zero = Vec::new();
    plan(
        engine.rules_query(),
        &players[..1],
        PlayerId(1),
        1,
        &mut zero,
    )
    .unwrap();
    assert!(zero.is_empty());
}
