//! What the record of an act keeps for a later reader, in the view of each
//! player: the keyword of an arrival, the activation of a mana ability and the
//! permanent that a player turned face up.
use crate::common::{
    advance_quietly, finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    counter_kind_id,
};

const SOURCE: &str = include_str!("recorded_acts.jsonl");
const DRONE: &str = "541f7525-a9a4-493d-b724-354ae6d37de5";
const FLYER: &str = "b5666c68-059d-4e32-9b04-548b3058430d";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const AGENTS: &str = "795a2b09-2ed1-4bc8-b6c9-fb26a81e6790";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const DREAD: &str = "aa1d8bfa-729a-4e10-8069-57a1d4f4392b";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The cards in the first main phase of A.
fn open(rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = rows
        .iter()
        .map(|(oracle, owner, zone)| card(oracle, *owner, *zone))
        .collect::<Vec<_>>();
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(MEMNITE, player, ZoneKind::Library)));
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([96; 16]), [96; 32], pack, &setup).unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.normal_turn_player == A {
            settle(&mut game, &mut id);
            return (game, id);
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
}

fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        committed(&pass(game, id));
    }
}

/// Resolve the triggers of the cards that the puzzle put into play. Each
/// choice takes its first object.
fn settle(game: &mut MagicEngine, id: &mut u64) {
    while zone_size(game, ZoneKind::Stack, None) != 0 {
        for _ in 0..2 {
            pass(game, id);
        }
        if let Some(choice) = game.pending_object_choice_decision() {
            let answer = choice.choose(choice.candidates[0]).unwrap();
            *id = game.pending_command_id().unwrap().0;
            committed(&issued(game, id, choice.authority, &answer));
        }
    }
}

fn zone_size(game: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    let location = flow.location(zone, player).unwrap();
    flow.objects_in(location).unwrap().len()
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let result = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, result);
    resolve(game, id);
}

/// Activate the ability with this index of a permanent of A.
fn activate(game: &mut MagicEngine, id: &mut u64, oracle: &str, ordinal: u32) -> MagicOutcome {
    let source = object_in(game, None, ZoneKind::Battlefield, oracle);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    };
    submit(game, id, A, command)
}

/// The activation costs {1}{U} less after the arrival. The only land is tapped,
/// so without the record nothing could pay for it.
#[test]
fn the_keyword_of_an_arrival_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[
        (DRONE, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (FLYER, A, ZoneKind::Hand),
    ]);
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let refused = activate(&mut copied, &mut 9000, DRONE, 1);
        assert!(
            !matches!(refused, MagicOutcome::Committed(_)),
            "{refused:?}"
        );
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    cast(&mut game, &mut id, FLYER);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "arrival", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        let result = activate(&mut copied, &mut local, DRONE, 1);
        finish_payment(&mut copied, &mut local, result);
        assert_eq!(zone_size(&copied, ZoneKind::Stack, None), 1, "{viewer:?}");
    }
}

#[test]
fn the_activation_of_a_mana_ability_is_observed_in_both_recipient_roots() {
    let (game, _) = open(&[(AGENTS, A, ZoneKind::Battlefield)]);
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        tap_mana_ability(&mut copied, &mut local);
        assert_eq!(zone_size(&copied, ZoneKind::Stack, None), 1, "{viewer:?}");
        for other in [A, B] {
            view_roundtrip_and_root(&copied, other, "reflexive trigger", "public record");
            let mut later = root(&copied, other).unwrap();
            resolve(&mut later, &mut 9500);
            assert_eq!(zone_size(&later, ZoneKind::Graveyard, Some(A)), 2);
            assert_eq!(zone_size(&later, ZoneKind::Library, Some(A)), 2);
            assert_eq!(zone_size(&later, ZoneKind::Library, Some(B)), 4);
        }
    }
}

fn tap_mana_ability(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, AGENTS);
    let activation = vizier_magic_wire::ManaAbilityActivation {
        source,
        ability_ordinal: 2,
        mana_kind: None,
        counters_removed: None,
        sacrifice: None,
    };
    committed(&submit(
        game,
        id,
        A,
        MagicCommand::ActivateManaAbility { activation },
    ));
}

#[test]
fn the_permanent_of_an_act_is_kept_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[(DREAD, A, ZoneKind::Battlefield)]);
    committed(&activate(&mut game, &mut id, MEMNITE, 0));
    assert_eq!(zone_size(&game, ZoneKind::Stack, None), 1);
    let kind = counter_kind_id(CounterKind::PlusOnePlusOne);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "turned permanent", "public record");
        let mut copied = root(&game, viewer).unwrap();
        resolve(&mut copied, &mut 9000);
        let counters = |oracle| {
            let object = object_in(&copied, None, ZoneKind::Battlefield, oracle);
            let state = copied.state().active_object(object).unwrap();
            state.counters.get(&kind).map_or(0, |count| count.get())
        };
        assert_eq!((counters(MEMNITE), counters(DREAD)), (1, 0), "{viewer:?}");
    }
}
