//! Empty-library and failed-draw continuations of the printed spell.
use super::*;
use vizier_magic_wire::state::{EndReason, MatchStatus, WinLossDraw};

const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn issued(game: &mut MagicEngine, command: &MagicCommand, id: u64) -> MagicOutcome {
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("issued action");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(id)
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(id),
        )
        .expect("authorized issued action");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(id)
        )
        .is_err()
    );
    assert_eq!(game.state(), &after);
    outcome
}

pub(super) fn issued_cast(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 7);
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let result = issued(game, &MagicCommand::CastSpell { object: spell }, *id);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        let result = crate::common::issued_payment(game, &payment, ClientCommandId(*id));
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "payment: {result:?}"
        );
    } else {
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "cast: {result:?}"
        );
    }
    *id += 1;
}

fn fixture_short(creature: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("revelation-source.jsonl"));
    let mut rows = vec![(SPELL, A, ZoneKind::Hand), (CAT, B, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 7));
    if creature {
        rows.push((BEAR, A, ZoneKind::Library));
    }
    rows.push((FOREST, A, ZoneKind::Library));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 6));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([168; 16]),
        [168; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    // The puzzle starts in A's first main phase without opening draws.
    // Pass through B's turn and A's next draw using ordinary commands.
    assert_eq!(
        region(&game, A, ZoneKind::Library).len(),
        1 + usize::from(creature)
    );
    assert_eq!(region(&game, B, ZoneKind::Library).len(), 6);
    assert_eq!(region(&game, A, ZoneKind::Hand).len(), 1);
    assert_eq!(region(&game, B, ZoneKind::Hand).len(), 1);
    let first_turn = game.state().active_flow_context().unwrap().flow().turn.turn;
    let mut reached = false;
    for _ in 0..100 {
        use vizier_magic_wire::state::{PriorityState, StepKind};

        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.turn > first_turn
            && turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            reached = true;
            break;
        }
        let attacker = turn.player.active().unwrap();
        let declaring = turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable;
        let outcome = if declaring {
            submit(
                &mut game,
                &mut id,
                attacker,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender: if attacker == A { B } else { A },
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            )
        } else {
            pass(&mut game, &mut id)
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    assert!(reached, "A's later main phase");
    assert_eq!(region(&game, A, ZoneKind::Hand).len(), 2);
    assert_eq!(region(&game, B, ZoneKind::Hand).len(), 2);
    assert_eq!(region(&game, B, ZoneKind::Library).len(), 5);
    object_in(&game, Some(A), ZoneKind::Hand, FOREST);
    if creature {
        object_in(&game, Some(A), ZoneKind::Library, BEAR);
    }
    assert_eq!(
        region(&game, A, ZoneKind::Library).len(),
        usize::from(creature),
        "setup must reach the intended actual library size"
    );
    game
}

#[test]
fn printed_empty_library_reveals_nothing_and_does_not_draw() {
    let initial = fixture_short(false);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("independent pre-cast root");
        let mut id = 1200;
        issued_cast(&mut game, &mut id);
        for player in [A, B] {
            view_roundtrip_and_root(&game, player, "Revelation", "empty library stack");
        }
        let before = region(&game, A, ZoneKind::Hand).len();
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "empty resolution: {outcome:?}"
        );
        assert!(game.pending_object_group_decision().is_none());
        assert_eq!(game.state().root_instance().players[&A].life.get(), 20);
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), before);
        assert!(region(&game, A, ZoneKind::Library).is_empty());
        assert!(matches!(game.state().status(), MatchStatus::InProgress));
        for player in [A, B] {
            view_roundtrip_and_root(&game, player, "Revelation", "empty resolved");
        }
    }
}

#[test]
fn printed_creature_draw_past_library_end_loses_after_resolution() {
    let initial = fixture_short(true);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("independent pre-cast root");
        let mut id = 1400;
        issued_cast(&mut game, &mut id);
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let result = pass(&mut game, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "scry: {result:?}"
        );
        for player in [A, B] {
            view_roundtrip_and_root(&game, player, "Revelation", "one-card scry");
        }
        assert!(root(&game, B).is_err(), "private decision remains with A");
        let mut chooser = root(&game, A).expect("independent chooser");
        let bear = object_in(&chooser, Some(A), ZoneKind::Library, BEAR);
        assert!(
            chooser
                .pending_object_group_decision()
                .unwrap()
                .candidates
                .contains(&bear)
        );
        let first_batch = chooser.batches().len();
        choose(&mut chooser, vec![]);
        assert_public_reveal(&chooser, first_batch, bear);
        assert_eq!(
            chooser.state().root_instance().players[&A].life.get(),
            22,
            "gain life before state-based loss"
        );
        let MatchStatus::Ended {
            outcomes, reason, ..
        } = chooser.state().status()
        else {
            panic!("failed draw must end the game")
        };
        assert_eq!(*reason, EndReason::EmptyLibrary);
        assert!(
            outcomes
                .iter()
                .any(|outcome| outcome.player == A && outcome.result == WinLossDraw::Loss)
        );
        assert!(
            outcomes
                .iter()
                .any(|outcome| outcome.player == B && outcome.result == WinLossDraw::Win)
        );
    }
}
