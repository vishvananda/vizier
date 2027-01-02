//! The totals of a vote are read again after one of its results waited.
use crate::common::{finish_payment, issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Hand, Library};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHOICE: &str = "ee7d2c2f-e32f-4be6-82ac-ff1e32055376";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn setup() -> MagicEngine {
    let pack = wire_pack(include_str!("vote_payoffs.jsonl"));
    let cards = [
        (CHOICE, A, Hand),
        (SWAMP, A, Battlefield),
        (SWAMP, A, Battlefield),
        (BEAR, B, Battlefield),
        (GIANT, B, Battlefield),
        (SWAMP, A, Library),
        (SWAMP, B, Library),
    ]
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
    MagicEngine::new_puzzle(MatchId([90; 16]), [90; 32], pack, &setup).unwrap()
}

/// `player` votes for the first option, death.
fn vote(game: &mut MagicEngine, player: PlayerId) {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(pending.authority, player);
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        player,
        &MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: pending.candidates[0],
        },
    );
}

/// Rules 608.2c and 701.38a. "If torture gets more votes" comes after the
/// sacrifice that waits, so the record of that wait holds both totals.
#[test]
fn a_sacrifice_between_two_reads_of_a_vote_resumes_from_its_root() {
    let mut game = setup();
    let mut id = 1;
    let object = object_in(&game, Some(A), Hand, CHOICE);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    pass(&mut game, &mut id);
    pass(&mut game, &mut id);
    vote(&mut game, A);
    vote(&mut game, B);
    // Only the asked player has a continuation to rebuild.
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Tyrant's Choice", "sacrifice");
    }
    let mut copy = root(&game, B).unwrap();
    for engine in [&mut game, &mut copy] {
        let bear = object_in(engine, None, Battlefield, BEAR);
        let pending = engine.pending_object_group_decision().unwrap();
        assert_eq!(pending.authority, B);
        assert_eq!(pending.candidates.len(), 2);
        let answer = pending.choose(vec![bear]).unwrap();
        let mut next = engine.pending_command_id().unwrap().0;
        let outcome = issued(engine, &mut next, B, &answer);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        object_in(engine, Some(B), Graveyard, BEAR);
        object_in(engine, None, Battlefield, GIANT);
        object_in(engine, Some(A), Graveyard, CHOICE);
        let players = &engine.state().root_instance().players;
        assert_eq!(players[&B].life.get(), 20);
    }
}
