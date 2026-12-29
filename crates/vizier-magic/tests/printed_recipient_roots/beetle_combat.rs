//! Combat and single-object controls for the printed card.
use super::*;

#[test]
fn printed_time_beetle_skulk_both_serialized_roots() {
    let (mut game, mut id) = fixture(ISLAND);
    blockers(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "time-beetle", "block decision");
        let mut branch = root(&game, viewer).expect("independent recipient root");
        let beetle = object_in(&branch, None, ZoneKind::Battlefield, BEETLE);
        let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
        let dwarf = object_in(&branch, None, ZoneKind::Battlefield, DWARF);
        let before = branch.state().clone();
        let mut bid = 1200;
        let illegal = MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: bear,
                attacker: beetle,
            }],
        };
        assert!(matches!(
            submit(&mut branch, &mut bid, B, illegal),
            MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
        ));
        assert_eq!(branch.state(), &before);
        // A rejected command still occupies its actor/command-id receipt.
        // The legal alternative is a new command, not a replay of that receipt.
        bid += 1;
        let legal = MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: dwarf,
                attacker: beetle,
            }],
        };
        assert!(
            branch
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(A, 7),
                    A,
                    &legal
                )
                .is_err()
        );
        let fence = branch.player_view_fence();
        let (mut projection, action) = wire_action(&branch, B, &legal);
        assert!(
            branch
                .player_view_dispatch_at(
                    &fence,
                    &mut ViewerProjection::for_player_view(A, 7),
                    &action,
                    ActorId(101),
                    ClientCommandId(bid)
                )
                .is_err()
        );
        assert_eq!(branch.state(), &before);
        let (meta, bound) = branch
            .player_view_dispatch_at(
                &fence,
                &mut projection,
                &action,
                ActorId(102),
                ClientCommandId(bid),
            )
            .unwrap();
        assert!(matches!(
            branch.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
    }
}

#[test]
fn printed_time_beetle_damage_time_travel_and_hidden_twin_roots() {
    let (mut game, mut id) = fixture(ISLAND);
    let (twin, _) = fixture(MOUNTAIN);
    assert_eq!(
        game.semantic_reference_graph(A).unwrap(),
        twin.semantic_reference_graph(A).unwrap(),
        "opponent hand identity stays hidden"
    );
    blockers(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "time-beetle", "before unblocked damage");
        for (answers, expected) in [
            (&[true, true][..], 2),
            (&[true, false][..], 0),
            (&[false][..], 1),
        ] {
            let mut branch = root(&game, viewer).expect("serialized independent combat root");
            let mut native = game.clone();
            let mut branch_id = 1600;
            let mut native_id = 1700;
            unblocked_to_choice(&mut branch, &mut branch_id);
            unblocked_to_choice(&mut native, &mut native_id);
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 19);
            assert_eq!(time_counters(&branch), 1);
            for &value in answers {
                assert!(matches!(
                    choose(&mut native, value),
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ));
                assert!(matches!(
                    choose(&mut branch, value),
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ));
            }
            assert!(native.pending_value_decision().is_none());
            assert!(branch.pending_value_decision().is_none());
            assert_eq!(time_counters(&branch), expected);
            assert_eq!(
                branch.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
}
