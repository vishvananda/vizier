//! What a created ability keeps of its creator, in the view of each player:
//! the card that the creator moved, the player that it targeted and the
//! number of the cards that it milled.
use crate::attacking_copies::life;
use crate::common::{
    advance_quietly, finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("kept_values.jsonl");
const LUCIUS: &str = "fa726aac-f4ae-4e34-ac08-36c1f50215f3";
const WHISPERS: &str = "47630b28-c0bc-4911-8d76-33c6fcabf2d7";
const SONG: &str = "ab4b6524-3667-4db3-b5cb-1b02ee944906";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The cards in the first main phase of A.
fn open(rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let lands = (0..3).map(|_| (MOUNTAIN, A, ZoneKind::Battlefield));
    let library = [A, B]
        .into_iter()
        .flat_map(|player| (0..6).map(move |_| (MEMNITE, player, ZoneKind::Library)));
    let cards = rows
        .iter()
        .copied()
        .chain(lands)
        .chain(library)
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
    let mut game = MagicEngine::new_puzzle(MatchId([97; 16]), [97; 32], pack, &setup).unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, |game| {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase == PhaseKind::PrecombatMain && turn.normal_turn_player == A
    });
    (game, id)
}

fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn advance(game: &mut MagicEngine, id: &mut u64, reached: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..60 {
        if reached(game) {
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("the step did not begin");
}

fn step(game: &MagicEngine) -> Option<StepKind> {
    game.state().active_flow_context().unwrap().flow().turn.step
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        committed(&pass(game, id));
    }
}

/// Answer the target decision that is open.
fn target(game: &mut MagicEngine, id: &mut u64, target: Target) -> MagicOutcome {
    let choice = game.pending_target_decision().expect("a target decision");
    let answer = choice.choose_single(target).expect("a legal target");
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, choice.authority, &answer)
}

/// A kills the creature, whatever triggers then.
fn bolt(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, BOLT);
    submit(game, id, A, MagicCommand::CastSpell { object });
    let victim = object_in(game, None, ZoneKind::Battlefield, oracle);
    let result = target(game, id, Target::Object(victim));
    finish_payment(game, id, result);
    for _ in 0..2 {
        pass(game, id);
    }
}

fn controller(game: &MagicEngine, oracle: &str) -> Option<PlayerId> {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object).unwrap().controller
}

#[test]
fn the_card_that_the_creator_moved_returns_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[
        (LUCIUS, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
    ]);
    bolt(&mut game, &mut id, LUCIUS);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    committed(&target(&mut game, &mut id, Target::Object(bear)));
    resolve(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Exile, LUCIUS);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "moved card", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        bolt(&mut copied, &mut local, BEAR);
        resolve(&mut copied, &mut local);
        assert_eq!(controller(&copied, LUCIUS), Some(A), "{viewer:?}");
    }
}

#[test]
fn the_player_that_the_creator_targeted_acts_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[
        (WHISPERS, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
    ]);
    bolt(&mut game, &mut id, BEAR);
    if game.pending_target_decision().is_some() {
        committed(&target(&mut game, &mut id, Target::Player(B)));
    }
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, BEAR);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "targeted player", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        advance(&mut copied, &mut local, |game| {
            step(game) == Some(StepKind::End)
        });
        resolve(&mut copied, &mut local);
        assert_eq!(controller(&copied, BEAR), Some(B), "{viewer:?}");
    }
}

#[test]
fn the_number_of_the_creator_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[(SONG, A, ZoneKind::Hand), (GIANT, A, ZoneKind::Battlefield)]);
    let object = object_in(&game, Some(A), ZoneKind::Hand, SONG);
    let result = submit(&mut game, &mut id, A, MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "milled cards", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        advance(&mut copied, &mut local, |game| {
            step(game) == Some(StepKind::DeclareAttackers)
        });
        let attacker = object_in(&copied, None, ZoneKind::Battlefield, GIANT);
        let attack = MagicCommand::DeclareAttackers {
            attackers: vec![attacker],
            defender: B,
            bands: vec![],
            attacker_defenders: vec![],
        };
        committed(&submit(&mut copied, &mut local, A, attack));
        resolve(&mut copied, &mut local);
        let power = copied.current_characteristics(attacker).unwrap().power;
        // Three, and one for each of the four milled creature cards.
        assert_eq!(power.unwrap().get(), 7, "{viewer:?}");
        assert_eq!(life(&copied, B), 20);
    }
}
