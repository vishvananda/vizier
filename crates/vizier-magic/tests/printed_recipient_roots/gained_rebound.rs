//! A spell that is cast already gains Rebound (rules 702.88a and 702.88c).
//! The root of a recipient must keep both the gained ability and the zone
//! the spell was cast from.
use crate::common::{
    advance_quietly, issued_payment_with_picks, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TAIGAM: &str = "e4cf3710-8600-4f95-abb2-faefdc25693d";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const STAGGERSHOCK: &str = "056c3b7d-b603-40b8-8404-18c2eb7e7129";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCES: &str = include_str!("gained_rebound_sources.jsonl");
const PRINTED_SOURCES: &str = include_str!("printed_rebound_sources.jsonl");

fn fixture(flame_jab: &str) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (TAIGAM, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (flame_jab, A, ZoneKind::Graveyard),
        (ISLAND, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 6));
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
        MatchId([88; 16]),
        [88; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

/// Attack with Taigam and continue to the second main phase.
fn attack(game: &mut MagicEngine, id: &mut u64) {
    let mut attacked = false;
    for _ in 0..40 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.phase == PhaseKind::PostcombatMain {
            assert!(attacked);
            return;
        }
        if flow.turn.step == Some(StepKind::DeclareAttackers)
            && flow.priority == PriorityState::Unavailable
        {
            let taigam = object_in(game, None, ZoneKind::Battlefield, TAIGAM);
            let outcome = submit(
                game,
                id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers: vec![taigam],
                    defender: B,
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            );
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            attacked = true;
            continue;
        }
        let outcome = if flow.turn.step == Some(StepKind::DeclareBlockers)
            && flow.priority == PriorityState::Unavailable
        {
            let blocks = Vec::new();
            submit(game, id, B, MagicCommand::DeclareBlockers { blocks })
        } else {
            advance_quietly(game, id)
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("no second main phase");
}

/// Cast a spell that targets the opponent and pay its cost.
fn cast_at_opponent(game: &mut MagicEngine, id: &mut u64, zone: ZoneKind, oracle: &str) {
    let object = object_in(game, Some(A), zone, oracle);
    let mut outcome = submit(game, id, A, MagicCommand::CastSpell { object });
    loop {
        outcome = match outcome {
            MagicOutcome::Suspended(choice) => {
                *id = game.pending_command_id().expect("target command").0;
                let command = choice.choose_single(Target::Player(B)).expect("opponent");
                submit(game, id, A, command)
            }
            MagicOutcome::SuspendedPayment(payment) => {
                let land = (zone == ZoneKind::Graveyard)
                    .then(|| object_in(game, Some(A), ZoneKind::Hand, ISLAND));
                let command = game.pending_command_id().expect("payment command");
                *id = command.0 + 1;
                issued_payment_with_picks(game, &payment, command, land.as_slice())
            }
            MagicOutcome::Committed(_) => return,
            other => panic!("cast: {other:?}"),
        };
    }
}

fn life(game: &MagicEngine) -> i64 {
    game.state().root_instance().players[&B].life.get()
}

/// Continue to the next upkeep of A and cast the exiled card again.
fn cast_again(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    for _ in 0..120 {
        let context = game.state().active_flow_context().unwrap();
        if matches!(context.flow().priority, PriorityState::Unavailable) {
            assert!(matches!(
                advance_quietly(game, id),
                MagicOutcome::Committed(_)
            ));
            continue;
        }
        match pass(game, id) {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedObjectChoice(choice) => {
                let card = object_in(game, None, ZoneKind::Exile, oracle);
                assert_eq!(choice.candidates, vec![card]);
                *id = game.pending_command_id().expect("rebound command").0;
                let decision = game.pending_object_choice_decision().expect("choice");
                let mut outcome = submit(game, id, A, decision.choose(card).unwrap());
                if let MagicOutcome::Suspended(target) = outcome {
                    *id = game.pending_command_id().expect("target command").0;
                    let command = target.choose_single(Target::Player(B)).expect("opponent");
                    outcome = submit(game, id, A, command);
                }
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
                resolve(game, id);
                return;
            }
            other => panic!("advance to the next upkeep: {other:?}"),
        }
    }
    panic!("no rebound offer at the next upkeep");
}

#[test]
fn a_gained_rebound_and_the_cast_zone_survive_both_recipient_roots() {
    let flame_jab = SOURCES
        .lines()
        .find(|line| line.contains("\"Flame Jab\""))
        .and_then(|line| line.split("\"oracle_id\":").nth(1))
        .and_then(|rest| rest.split('"').nth(1))
        .expect("Flame Jab row");
    let mut game = fixture(flame_jab);
    let mut id = 1;
    attack(&mut game, &mut id);
    let after_combat = life(&game);
    // Flame Jab is cast from the graveyard. Shock is cast from the hand.
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    cast_at_opponent(&mut game, &mut id, ZoneKind::Graveyard, flame_jab);
    cast_at_opponent(&mut game, &mut id, ZoneKind::Hand, SHOCK);
    // The trigger of Taigam resolves and Shock gains Rebound.
    resolve(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Stack, SHOCK);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "gained-rebound", "on-stack");
        let mut copy = root(&game, viewer).expect("root with the record on the stack");
        let mut command = 1000 * u64::from(viewer.0);
        resolve(&mut copy, &mut command);
        object_in(&copy, None, ZoneKind::Exile, SHOCK);
        resolve(&mut copy, &mut command);
        object_in(&copy, Some(A), ZoneKind::Graveyard, flame_jab);
        assert_eq!(life(&copy), after_combat - 3);
        cast_again(&mut copy, &mut command, SHOCK);
        object_in(&copy, Some(A), ZoneKind::Graveyard, SHOCK);
        assert_eq!(life(&copy), after_combat - 5);
    }
}

/// A release that holds a printed rebound spell and asks nothing else about a
/// cast.
#[test]
fn a_printed_rebound_keeps_the_cast_zone_in_both_recipient_roots() {
    let pack = wire_pack(PRINTED_SOURCES);
    let mut rows = vec![(STAGGERSHOCK, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            6,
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
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([89; 16]), [89; 32], pack, &setup).unwrap();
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
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
    cast_at_opponent(&mut game, &mut id, ZoneKind::Hand, STAGGERSHOCK);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "printed-rebound", "on-stack");
        let mut copy = root(&game, viewer).expect("root with the spell on the stack");
        let mut command = 1000 * u64::from(viewer.0);
        resolve(&mut copy, &mut command);
        object_in(&copy, None, ZoneKind::Exile, STAGGERSHOCK);
        cast_again(&mut copy, &mut command, STAGGERSHOCK);
        object_in(&copy, Some(A), ZoneKind::Graveyard, STAGGERSHOCK);
        assert_eq!(life(&copy), 16);
    }
}
