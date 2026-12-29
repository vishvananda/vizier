use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, ViewerProjection};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const SPELL: &str = "6562f141-7f57-4218-b873-f2fc0211e124";
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
pub(super) const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

#[derive(Clone, Copy)]
pub(super) enum Hand {
    Mixed,
    One,
    Empty,
}

fn at_main(game: &MagicEngine) -> bool {
    let flow = game.state().active_flow_context().unwrap();
    flow.flow().turn.player.active() == Some(A)
        && flow.flow().turn.phase == PhaseKind::PrecombatMain
        && flow.flow().turn.step.is_none()
        && matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == A)
}

fn next_main(game: &mut MagicEngine, id: &mut u64) {
    // The first pass leaves the current priority window. The next A main
    // phase is reached only by passing through all intervening turn steps.
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let mut b_land_played = false;
    for _ in 0..200 {
        if at_main(game) {
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let active = flow.flow().turn.player.active().expect("active player");
        // B draws on each intervening turn. Playing one Mountain in B's
        // main phase keeps the kept seven-card hand within the cleanup limit.
        if active == B
            && !b_land_played
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
            && flow.flow().turn.step.is_none()
            && matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == B)
        {
            let land = object_in(game, Some(B), ZoneKind::Hand, MOUNTAIN);
            let outcome = submit(game, id, B, MagicCommand::PlayLand { object: land });
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "B land: {outcome:?}"
            );
            b_land_played = true;
            continue;
        }
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match flow.flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: if active == A { B } else { A },
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    game,
                    id,
                    if active == A { B } else { A },
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority: {step:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "history: {outcome:?}"
        );
    }
    panic!("next precombat main phase");
}

pub(super) fn before_cast(hand: Hand) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("carnage_sources.jsonl"));
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let bear = pack.id_for_oracle(BEAR).unwrap();
    let spell = pack.id_for_oracle(SPELL).unwrap();
    let thopter = pack.id_for_oracle(THOPTER).unwrap();
    let memnite = pack.id_for_oracle(MEMNITE).unwrap();
    // Bottom-to-top ordered decks, with seven-card kept opening hands. The
    // free printed creatures are cast normally before the spell's third turn.
    let (draw_two, mut top) = match hand {
        Hand::Mixed => (
            [bear, mountain],
            vec![
                mountain, mountain, mountain, spell, thopter, thopter, thopter,
            ],
        ),
        Hand::One => (
            [mountain, bear],
            vec![
                mountain, mountain, spell, thopter, thopter, thopter, thopter,
            ],
        ),
        Hand::Empty => (
            [mountain, mountain],
            vec![mountain, spell, thopter, thopter, thopter, thopter, memnite],
        ),
    };
    let mut first = vec![mountain; 51];
    first.push(draw_two[1]);
    first.push(draw_two[0]);
    first.append(&mut top);
    let second = vec![mountain; 60];
    let mut game = MagicEngine::new_with_opening_hands(
        MatchId([106; 16]),
        [106; 32],
        pack,
        [(A, first), (B, second)],
        7,
    )
    .expect("deck-based game");
    let mut id = 1;
    for _ in 0..100 {
        if at_main(&game) {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(at_main(&game));
    let free_cards = match hand {
        Hand::Mixed => 3,
        Hand::One => 4,
        Hand::Empty => 5,
    };
    for index in 0..free_cards {
        let oracle = if index == 4 { MEMNITE } else { THOPTER };
        let object = object_in(&game, Some(A), ZoneKind::Hand, oracle);
        let outcome = submit(&mut game, &mut id, A, MagicCommand::CastSpell { object });
        finish_payment(&mut game, &mut id, outcome);
        for _ in 0..2 {
            assert!(matches!(
                pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
    }
    for turn in 0..3 {
        let land = object_in(&game, Some(A), ZoneKind::Hand, MOUNTAIN);
        let result = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::PlayLand { object: land },
        );
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "land play: {result:?}"
        );
        if turn < 2 {
            next_main(&mut game, &mut id);
        }
    }
    let expected = match hand {
        Hand::Mixed => 3,
        Hand::One => 2,
        Hand::Empty => 1,
    };
    assert_eq!(region(&game, A, ZoneKind::Hand).len(), expected);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "carnage", "before cast");
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
    (game, id)
}

/// Bind a capability to its issuing fence; reject an observer and reuse.
pub(super) fn issued(
    game: &mut MagicEngine,
    command: &MagicCommand,
    id: ClientCommandId,
) -> MagicOutcome {
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .expect("acting recipient receives action");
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
            id
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), id)
        .expect("issued action dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), id)
            .is_err(),
        "old issued capability must be stale"
    );
    assert_eq!(game.state(), &after);
    outcome
}

pub(super) fn cast(game: &mut MagicEngine, id: &mut u64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(
        game,
        &MagicCommand::CastSpell { object: spell },
        ClientCommandId(*id),
    );
    match outcome {
        MagicOutcome::Committed(_) => *id += 1,
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                view_roundtrip_and_root(game, viewer, "carnage", "payment");
            }
            let pending = game.pending_command_id().unwrap();
            assert_eq!(payment.player, A);
            let _ = crate::common::issued_payment(game, &payment, pending);
            *id = pending.0 + 1;
        }
        other => panic!("cast/payment: {other:?}"),
    }
}
