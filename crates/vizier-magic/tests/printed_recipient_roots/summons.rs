//! Summons of Saruman asks for the Army before it resolves, then mills and
//! offers a milled spell (rules 701.47a and 608.2g). The root of each
//! recipient keeps both waits and resolves to the same spell and counters.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUMMONS: &str = "aede5485-7b8c-4e29-a3a4-9a3513dc733f";
const CHANGELING: &str = "338f0ab6-f744-4e5a-a358-05e71b93758d";
const AUTOMATON: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const DIVINATION: &str = "273b339c-964b-4a18-8eb5-ceb8abcdfd9e";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn setup() -> MagicEngine {
    let pack = wire_pack(include_str!("summons.jsonl"));
    let mut rows = vec![
        (SUMMONS, A, ZoneKind::Hand),
        (CHANGELING, A, ZoneKind::Battlefield),
        (AUTOMATON, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Library),
        (DIVINATION, A, ZoneKind::Library),
        (BEARS, A, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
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
        MatchId([95; 16]),
        [95; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn next_id(game: &MagicEngine) -> u64 {
    game.pending_command_id().expect("pending command").0
}

/// Casts with X of three and passes until the question for the Army.
fn army_question() -> MagicEngine {
    let mut game = setup();
    let mut id = 100;
    for land in [ISLAND, MOUNTAIN] {
        tap_mana(&mut game, &mut id, A, land, 1);
    }
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, SUMMONS);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    let variables = game.pending_variable_decision().expect("X decision");
    let command = variables.choose_x(3_i64.into()).expect("three");
    let mut id = next_id(&game);
    let outcome = issued(&mut game, &mut id, A, &command);
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let payment = game.pending_payment().expect("payment");
        let command_id = game.pending_command_id().expect("payment command");
        let paid = issued_payment(&mut game, &payment, command_id);
        assert!(matches!(paid, MagicOutcome::Committed(_)), "{paid:?}");
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    let mut id = 200;
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    game
}

fn choose(game: &mut MagicEngine, object: ObjectId) -> MagicOutcome {
    let pending = game
        .pending_object_choice_decision()
        .expect("object choice");
    assert_eq!(pending.authority, A);
    let command = pending.choose(object).expect("offered object");
    let mut id = next_id(game);
    issued(game, &mut id, A, &command)
}

fn counters(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

#[test]
fn the_army_and_the_offered_milled_spell_resolve_from_independent_roots() {
    let army = army_question();
    for viewer in [A, B] {
        view_roundtrip_and_root(&army, viewer, "summons", "army");
    }
    let mut game = root(&army, A).expect("controller root");
    let changeling = object_in(&game, None, ZoneKind::Battlefield, CHANGELING);
    let outcome = choose(&mut game, changeling);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    // The Army has its counters and the milled cards are public.
    assert_eq!(counters(&game, CHANGELING), 5);
    assert_eq!(counters(&game, AUTOMATON), 1);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "summons", "offer");
    }
    let seen = root(&game, A).expect("controller root");
    for card in [BOLT, DIVINATION, BEARS] {
        object_in(&seen, Some(A), ZoneKind::Graveyard, card);
    }
    let mut copy = root(&game, A).expect("controller root");
    let bolt = object_in(&copy, Some(A), ZoneKind::Graveyard, BOLT);
    let bears = object_in(&copy, Some(A), ZoneKind::Graveyard, BEARS);
    assert!(
        copy.pending_object_choice_decision()
            .unwrap()
            .choose(bears)
            .is_none()
    );
    let outcome = choose(&mut copy, bolt);
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let targets = copy.pending_target_decision().expect("bolt target");
    let command = targets.choose_single(Target::Player(B)).expect("player");
    let mut id = next_id(&copy);
    let outcome = issued(&mut copy, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let mut id = 500;
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(copy.state().root_instance().players[&B].life.get(), 17);
}
