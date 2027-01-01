//! The face supplied by the current layer calculation supersedes printed
//! types. Keep both the creature requirement and the live source operand.
use super::*;
use crate::game::test_support::node_fixture_pack;
use crate::{PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const SOURCE: &str = include_str!("../../tests/printed_recipient_roots/realmwalker.jsonl");
const WALKER: &str = "b81eaa2f-0554-41c6-bdf6-d1cb73b8f56f";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

#[test]
fn library_cast_choice_reads_current_card_types_and_needs_a_choice() {
    let pack = node_fixture_pack(SOURCE);
    let cards = [
        (WALKER, PlayerId(1), ZoneKind::Battlefield),
        (BEAR, PlayerId(1), ZoneKind::Library),
        (CRAB, PlayerId(2), ZoneKind::Library),
    ]
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    let game = MagicEngine::new_puzzle(
        MatchId([122; 16]),
        [122; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards.to_vec(),
        },
    )
    .unwrap();
    let pack = &game.pack;
    let player = PlayerId(1);
    let top = game.objects_in(game.location(ZoneKind::Library, Some(player)))[0];
    // A settled source with no entry designation still grants the look.
    assert!(crate::game::library_top_permission::can_look(&game, player));
    assert!(!casts_for_the_mana_cost(&game, player, top));
    let face = pack
        .default_face(pack.id_for_oracle(BEAR).unwrap())
        .unwrap();
    let printed = pack
        .default_face(pack.id_for_oracle(WALKER).unwrap())
        .unwrap();
    let row = printed
        .abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
        .flat_map(|ability| rows(pack, ability))
        .map(|(_, row)| row)
        .find(|row| row.binds_source)
        .unwrap();
    let subtype = pack.catalog().registries.subtypes.id_for("Crab").unwrap();
    let filter = PermissionFilter {
        predicate: row.predicate.unwrap(),
        words: row.words,
        substitutions: &[],
        source: Some(PredicateInput::SourceCreatureType(Some(subtype))),
    };
    let admits = |shown: &crate::state::CurrentCharacteristics| {
        crate::game::cost_spell_filter::shown_face_matches(pack, face.id, shown, filter)
    };
    let mut shown = game.current_characteristics(top).unwrap();
    assert!(!admits(&shown));
    shown.type_line.subtypes = [subtype].into();
    assert!(admits(&shown));
    shown.type_line.card_types = vizier_content_magic::TypeList::default();
    assert!(!admits(&shown));
}
