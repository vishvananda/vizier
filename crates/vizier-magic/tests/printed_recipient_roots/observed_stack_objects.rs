//! An observer keeps the ability that an event put on the stack, and a created
//! observer waits for the next one, in the view of each player.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    counter_kind_id,
};

const SOURCE: &str = include_str!("observed_stack_objects.jsonl");
const ERTHA_JO: &str = "0a66ce8b-af99-411f-8ecb-52a5d2f6af3d";
const DYNAHEIR: &str = "a968524a-3d2d-4c0c-8f66-bfbfb9ff3c36";
const SORCERER: &str = "5e961d15-5972-4e4b-9385-1cd7cd7c6bbe";
const BALLISTA: &str = "4b515bb0-f275-4400-8032-3173b799ab40";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The permanents, each with its owner and its +1/+1 counters, in the first
/// main phase of A.
fn open(rows: &[(&str, PlayerId, u32)], swamps: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let card = |oracle: &str, owner, zone, plus_one_counters| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters,
        attached_to: None,
    };
    let mut cards = rows
        .iter()
        .map(|(oracle, owner, counters)| card(oracle, *owner, ZoneKind::Battlefield, *counters))
        .collect::<Vec<_>>();
    cards.extend((0..swamps).map(|_| card(SWAMP, A, ZoneKind::Battlefield, 0)));
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(SWAMP, player, ZoneKind::Library, 0)));
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([95; 16]), [95; 32], pack, &setup).unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            resolve_all(&mut game, &mut id);
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
}

fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn stacked(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    let location = flow.location(ZoneKind::Stack, None).unwrap();
    flow.objects_in(location).unwrap().len()
}

fn resolve_all(game: &mut MagicEngine, id: &mut u64) {
    while stacked(game) != 0 {
        committed(&pass(game, id));
    }
}

/// Activate the ability of this paragraph of a permanent of A, with its target
/// and its mana.
fn activate(
    game: &mut MagicEngine,
    id: &mut u64,
    (oracle, paragraph): (&str, u32),
    target: Option<Target>,
) {
    let source = object_in(game, None, ZoneKind::Battlefield, oracle);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: paragraph - 1,
        },
    };
    let mut result = submit(game, id, A, command);
    if let Some(target) = target {
        let MagicOutcome::Suspended(choice) = result else {
            panic!("expected the target of the ability: {result:?}")
        };
        result = submit(game, id, A, choice.choose_single(target).unwrap());
    }
    finish_payment(game, id, result);
}

fn growth(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let state = game.state().active_object(object).unwrap();
    state
        .counters
        .get(&counter_kind_id(CounterKind::PlusOnePlusOne))
        .map_or(0, |count| count.get())
}

#[test]
fn the_observed_ability_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[(ERTHA_JO, A, 0), (SORCERER, A, 0), (BALLISTA, B, 1)], 0);
    activate(&mut game, &mut id, (SORCERER, 1), Some(Target::Player(B)));
    assert_eq!(stacked(&game), 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "observed ability", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        for _ in 0..2 {
            pass(&mut copied, &mut local);
        }
        let pending = copied.pending_target_decision().unwrap().clone();
        let other = object_in(&copied, None, ZoneKind::Battlefield, BALLISTA);
        local = copied.pending_command_id().unwrap().0;
        let answer = pending.choose_single(Target::Object(other)).unwrap();
        committed(&issued(&mut copied, &mut local, A, &answer));
        resolve_all(&mut copied, &mut local);
        object_in(&copied, Some(B), ZoneKind::Graveyard, BALLISTA);
        object_in(&copied, None, ZoneKind::Battlefield, SORCERER);
        let life = copied.state().active_instance().players[&B].life.get();
        assert_eq!(life, 19, "{viewer:?}");
    }
}

#[test]
fn the_wait_for_the_next_ability_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[(DYNAHEIR, A, 0), (BALLISTA, A, 1)], 8);
    activate(&mut game, &mut id, (DYNAHEIR, 3), None);
    resolve_all(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "waiting observer", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        for (waiting, counters) in [(2, 3), (1, 4)] {
            tap_mana(&mut copied, &mut local, A, SWAMP, 4);
            activate(&mut copied, &mut local, (BALLISTA, 2), None);
            assert_eq!(stacked(&copied), waiting, "{viewer:?}");
            resolve_all(&mut copied, &mut local);
            assert_eq!(growth(&copied, BALLISTA), counters, "{viewer:?}");
        }
    }
}
