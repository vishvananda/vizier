//! A search after an optional discard compares each card with the discarded
//! one. The wait keeps that card when the discard is complete (rule 608.2h).
use crate::common::{finish_payment, issued, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::DecisionValue;
use vizier_magic_wire::state::ZoneKind::{self, Battlefield, Exile, Graveyard, Hand, Library};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DISCIPLE: &str = "34ace274-8401-4e3c-89cd-75fe2337bf7d";
const VITALIZE: &str = "cd3226c6-bd47-4246-8ab3-01316c5d1809";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const STONE: &str = "c97361b5-af16-4a7b-af85-a429dbaf4ad2";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PEACE: &str = "087f9ad7-e74f-40e2-8102-1ed2925d0418";
const LENG: &str = "867def48-4be8-4056-bcf1-d6b00450b9a3";

fn setup(partner: Option<(&str, PlayerId)>) -> MagicEngine {
    let pack = wire_pack(include_str!("paid_search.jsonl"));
    let rows = [
        (DISCIPLE, A, Battlefield),
        (FOREST, A, Battlefield),
        (VITALIZE, A, Hand),
        (BEAR, A, Hand),
        (GIANT, A, Hand),
        (STONE, A, Library),
        (GIANT, A, Library),
        (BEAR, A, Library),
        (FOREST, A, Library),
        (FOREST, B, Library),
    ];
    let cards = rows
        .into_iter()
        .chain(partner.map(|(oracle, owner)| (oracle, owner, Battlefield)))
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: oracle == DISCIPLE,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    MagicEngine::new_puzzle(MatchId([89; 16]), [89; 32], pack, &setup).unwrap()
}

/// `A` takes the offer to discard a card.
fn accept(game: &mut MagicEngine) {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(pending.authority, A);
    let mut id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::Bool(true),
    };
    issued(game, &mut id, A, &command);
}

/// Answer the one object question of `A` and check both recipients before it.
fn answer(game: &mut MagicEngine, oracle: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Disciple of Deceit", "private question");
    }
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(pending.authority, A);
    let wanted = game.card_pack().id_for_oracle(oracle);
    let card = pending
        .candidates
        .iter()
        .copied()
        .find(|card| definition(game, *card) == wanted)
        .unwrap();
    let command = pending.choose(vec![card]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
        ),
        "{outcome:?}"
    );
}

fn definition(game: &MagicEngine, card: vizier_core::ObjectId) -> Option<vizier_core::CardDefId> {
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(object, _)| *object == card)
        .and_then(|(_, row)| row.representation.card_like())
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
}

/// `A` discards the Bear for the ability of Disciple of Deceit.
fn discarding(partner: Option<(&str, PlayerId)>) -> MagicEngine {
    let mut game = setup(partner);
    let mut id = 1;
    let object = object_in(&game, Some(A), Hand, VITALIZE);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    pass(&mut game, &mut id);
    pass(&mut game, &mut id);
    accept(&mut game);
    answer(&mut game, BEAR);
    game
}

/// The definitions that the open group question offers, in a fixed order.
fn offered(game: &MagicEngine) -> Vec<vizier_core::CardDefId> {
    let pending = game.pending_object_group_decision().unwrap();
    let mut found = pending
        .candidates
        .iter()
        .map(|card| definition(game, *card).unwrap())
        .collect::<Vec<_>>();
    found.sort_unstable();
    found
}

#[test]
fn a_search_reads_the_discarded_card_from_its_recipient_root() {
    for (partner, left_to) in [(None, Graveyard), (Some((PEACE, B)), Exile)] {
        let game = discarding(partner);
        let owner = |zone: ZoneKind| (zone == Graveyard).then_some(A);
        object_in(&game, owner(left_to), left_to, BEAR);
        // Only the searching player sees the library. The other one sees
        // that a search waits.
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "Disciple of Deceit", "search");
        }
        // The root has to read the mana value again, so it offers the same
        // two cards and it finds one of them.
        let mut copy = root(&game, A).unwrap();
        let mut expected = [BEAR, STONE]
            .map(|oracle| game.card_pack().id_for_oracle(oracle).unwrap())
            .to_vec();
        expected.sort_unstable();
        assert_eq!(offered(&game), expected);
        assert_eq!(offered(&copy), expected);
        answer(&mut copy, STONE);
        object_in(&copy, Some(A), Hand, STONE);
        object_in(&copy, owner(left_to), left_to, BEAR);
        assert_eq!(region(&copy, A, Library).len(), 3);
    }
}

/// Rules 614.1a, 701.9c and 701.23c. The place of the card is asked after the
/// offer and the choice, and before the search. A card that goes unseen into
/// the library has no mana value, so the search finds nothing. It does not
/// find the Forest, which has mana value 0.
#[test]
fn the_place_of_a_discarded_card_is_asked_from_its_recipient_root() {
    for to_library in [false, true] {
        let game = discarding(Some((LENG, A)));
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "Disciple of Deceit", "placement");
        }
        let mut copy = root(&game, A).unwrap();
        let pending = copy.pending_discard_placement_decision().unwrap();
        assert_eq!(pending.authority, A);
        let card = object_in(&copy, Some(A), Hand, BEAR);
        assert_eq!(pending.cards, [card]);
        let placed = if to_library { vec![card] } else { Vec::new() };
        let command = pending.choose(placed).unwrap();
        let mut id = copy.pending_command_id().unwrap().0;
        let outcome = issued(&mut copy, &mut id, A, &command);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
        if to_library {
            assert!(copy.pending_object_group_decision().is_none());
            assert_eq!(region(&copy, A, Library).len(), 5);
            assert_eq!(region(&copy, A, Graveyard).len(), 1);
        } else {
            object_in(&copy, Some(A), Graveyard, BEAR);
            assert_eq!(offered(&copy).len(), 2);
            answer(&mut copy, STONE);
            object_in(&copy, Some(A), Hand, STONE);
        }
    }
}
