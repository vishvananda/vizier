use super::*;

#[test]
fn player_view_rejects_a_graph_with_different_public_turn_order() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 11);
    let view = player_view(&engine, &mut projection).unwrap();
    let mut graph = view.recipient().graph().clone();
    graph.topology.player_ring.reverse();
    graph.validate_topology().unwrap();
    assert_eq!(
        bindings::validate(view.view(), &graph),
        Err(PlayerViewError::InconsistentFact("player.topology"))
    );
    graph.topology = view.recipient().graph().topology.clone();
    graph.topology.participants.seats.clear();
    assert_eq!(
        bindings::validate(view.view(), &graph),
        Err(PlayerViewError::InconsistentFact("player.topology"))
    );
}

#[test]
fn player_view_binds_each_starting_order_through_opening_choices() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let mountain = pack.id_for_name("Mountain").unwrap();
    for players in [[PlayerId(1), PlayerId(2)], [PlayerId(2), PlayerId(1)]] {
        let mut engine = MagicEngine::new_shuffled_pinned_scenario(
            MatchId([95; 16]),
            [96; 32],
            pack.clone(),
            crate::PinnedMatchDecks {
                main: players.map(|player| {
                    (
                        player,
                        vec![if player.0 == 1 { forest } else { mountain }; 40],
                    )
                }),
                sideboards: players.map(|player| (player, vec![])),
            },
            &crate::PinnedMatchScenario {
                opening_ante: None,
                opening_hand: 7,
                starting_life: players.map(|player| if player.0 == 1 { 11 } else { 10 }),
                ante: true,
                opening_permanents: vec![],
            },
            Hash256([97; 32]),
        )
        .unwrap();
        let mut driver = crate::game::test_support::Driver::new();
        for next in players.into_iter().map(Some).chain([None]) {
            for viewer in players {
                let mut projection = ViewerProjection::for_player_view(viewer, 11);
                let view = player_view(&engine, &mut projection).unwrap();
                assert_eq!(
                    view.view()
                        .players
                        .iter()
                        .map(|player| player.id)
                        .collect::<Vec<_>>(),
                    players
                );
                for player in &view.view().players {
                    assert_eq!(player.life, if player.id.0 == 1 { 11 } else { 10 });
                }
                assert_eq!(
                    view.view()
                        .actions
                        .iter()
                        .any(|action| { action.kind == crate::VisibleActionKind::KeepOpeningHand }),
                    next == Some(viewer)
                );
            }
            if let Some(player) = next {
                driver.commit(&mut engine, player, MagicCommand::KeepOpeningHand);
            }
        }
    }
}

#[test]
fn player_view_rejects_duplicate_graph_player_identity() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 11);
    let view = player_view(&engine, &mut projection).unwrap();
    let mut graph = view.recipient().graph().clone();
    graph.players[1].id = graph.players[0].id;
    assert_eq!(
        bindings::validate(view.view(), &graph),
        Err(PlayerViewError::InconsistentFact("player.identity"))
    );
}
