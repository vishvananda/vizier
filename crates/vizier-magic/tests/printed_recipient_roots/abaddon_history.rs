//! Printed life-loss history across a turn boundary and recipient roots.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, TurnId, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ABADDON: &str = "8dedb9a7-0afa-4dff-b124-2344c170f11a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("abaddon_history_sources.jsonl"));
    let mut rows = vec![
        (ABADDON, A, ZoneKind::Hand),
        (GIANT, A, ZoneKind::Hand),
        (SWORDS, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SHOCK, A, ZoneKind::Hand), 3));
    // Each cost below names the sources it taps. Surplus red sources also
    // prevent an alternative legal payment plan from starving a later cast.
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield),
        20,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            8,
        ));
    }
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
    MagicEngine::new_puzzle(
        MatchId([161; 16]),
        [161; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Abaddon history", stage);
    }
}

fn life(game: &MagicEngine) -> i64 {
    game.state().root_instance().players[&B].life.get()
}

fn stack_len(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn advance_to_main(game: &mut MagicEngine, id: &mut u64, after: Option<TurnId>) {
    for _ in 0..200 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && after.is_none_or(|old| turn.turn > old)
            && matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == A)
        {
            return;
        }
        let active = turn.player.active().expect("active player");
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match turn.step {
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
            "advance: {outcome:?}"
        );
    }
    panic!("next A main phase not reached");
}

fn finish_payment(game: &mut MagicEngine, id: &mut u64, out: MagicOutcome) {
    match out {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            views(game, "payment continuation");
            let pending = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(pending)),
                MagicOutcome::Committed(_)
            ));
            *id = pending + 1;
        }
        other => panic!("payment: {other:?}"),
    }
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_eq!(stack_len(game), 0);
}

fn target_spell(game: &mut MagicEngine, id: &mut u64, oracle: &str, target: Target) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    let MagicOutcome::Suspended(decision) = out else {
        panic!("target: {out:?}")
    };
    views(game, "target continuation");
    *id = game.pending_command_id().unwrap().0;
    let choice = decision.choose_single(target).expect("legal target");
    let out = issued(game, id, A, &choice);
    finish_payment(game, id, out);
    assert_eq!(stack_len(game), 1);
    resolve(game, id);
}

fn shock(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, MOUNTAIN, 1);
    target_spell(game, id, SHOCK, Target::Player(B));
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object });
    finish_payment(game, id, out);
}

#[test]
fn printed_abaddon_opponent_life_loss_history_survives_recipient_roots() {
    for enough in [false, true] {
        let mut game = fixture();
        let mut id = 1;
        views(&game, "initial");
        advance_to_main(&mut game, &mut id, None);
        shock(&mut game, &mut id);
        assert_eq!(life(&game), 18, "previous-turn damage");
        let previous = game.state().active_flow_context().unwrap().flow().turn.turn;
        advance_to_main(&mut game, &mut id, Some(previous));
        views(&game, "new turn before damage");

        shock(&mut game, &mut id);
        assert_eq!(life(&game), 16);
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
        let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        target_spell(&mut game, &mut id, SWORDS, Target::Object(bear));
        object_in(&game, None, ZoneKind::Exile, BEAR);
        assert_eq!(life(&game), 18, "the creature's controller gains two life");
        if enough {
            shock(&mut game, &mut id);
        }
        assert_eq!(life(&game), if enough { 16 } else { 18 });

        // Abaddon is cast after the damage and gain, so the damage spells
        // cannot themselves acquire cascade from its standing ability.
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
        tap_mana(&mut game, &mut id, A, ISLAND, 1);
        tap_mana(&mut game, &mut id, A, SWAMP, 1);
        cast(&mut game, &mut id, ABADDON);
        assert_eq!(stack_len(&game), 1);
        resolve(&mut game, &mut id);
        object_in(&game, None, ZoneKind::Battlefield, ABADDON);
        views(&game, "history before cast");

        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("decoded history recipient root");
            let mut next = 1000 + u64::from(viewer.0) * 100;
            tap_mana(&mut branch, &mut next, A, MOUNTAIN, 4);
            cast(&mut branch, &mut next, GIANT);
            object_in(&branch, None, ZoneKind::Stack, GIANT);
            assert_eq!(
                stack_len(&branch),
                if enough { 2 } else { 1 },
                "four-mana spell: current-turn loss is {} despite previous loss and gain; viewer {viewer:?}",
                if enough { 4 } else { 2 }
            );
            views(&branch, "spell and possible cascade trigger");
            for stack_viewer in [A, B] {
                let rebuilt = root(&branch, stack_viewer).expect("decoded stack recipient root");
                assert_eq!(stack_len(&rebuilt), if enough { 2 } else { 1 });
                object_in(&rebuilt, None, ZoneKind::Stack, GIANT);
                assert_eq!(life(&rebuilt), if enough { 16 } else { 18 });
            }
        }
    }
}
