//! The free cast of Counterlash reads the card types of the countered spell
//! while the ability resolves (rules 205.2a, 601.3e and 608.2h). The root of
//! each recipient keeps that offer.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const COUNTERLASH: &str = "16de96d0-a58e-42a7-9a13-45358542a246";
const DUST: &str = "14693689-d087-43b6-9c3f-63ab0648fc20";
const BLOSSOM: &str = "fb868840-09fa-49b1-85cb-b08ad065e972";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("shared_type_offer_sources.jsonl");

/// A casts Bitterblossom, and A holds the two spells that answer it.
fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (BLOSSOM, A, ZoneKind::Hand),
        (COUNTERLASH, B, ZoneKind::Hand),
        (DUST, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Battlefield), 6));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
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
    MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn an_offer_of_a_shared_card_type_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    let blossom = object_in(&game, Some(A), ZoneKind::Hand, BLOSSOM);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: blossom },
    );
    finish_payment(&mut game, &mut id, outcome);
    let spell = object_in(&game, None, ZoneKind::Stack, BLOSSOM);
    pass(&mut game, &mut id);
    tap_mana(&mut game, &mut id, B, ISLAND, 6);
    cast_target(&mut game, &mut id, B, COUNTERLASH, spell);
    pass(&mut game, &mut id);
    let outcome = pass(&mut game, &mut id);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("offer: {outcome:?}");
    };
    // All Is Dust shares only Kindred with the countered spell.
    assert_eq!(offer.candidates.len(), 1);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "shared-type-offer", "offer");
    }
    // A view of the other player holds no authority to answer.
    match root(&game, A) {
        Ok(_) | Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    let mut copy = root(&game, B).expect("root of the chooser");
    let mut command = copy.pending_command_id().expect("offer command").0;
    let decision = copy.pending_object_choice_decision().expect("offer");
    let card = decision.candidates[0];
    let outcome = submit(&mut copy, &mut command, B, decision.choose(card).unwrap());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(&mut copy, &mut command);
    object_in(&copy, Some(A), ZoneKind::Graveyard, BLOSSOM);
    object_in(&copy, Some(B), ZoneKind::Graveyard, DUST);
}
