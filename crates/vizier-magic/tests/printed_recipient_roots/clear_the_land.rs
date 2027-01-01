//! A public observation across two short libraries and one simultaneous entry.
use crate::public_reveal::{A, B, BEARS, MOUNTAIN, SHOCK, cast, check_permanent, game};
use crate::{common, knight};
use vizier_magic_wire::MagicEngine;
use vizier_magic_wire::state::ZoneKind;

const SPELL: &str = "4604c729-8d2d-4b2b-a95c-5245563637e6";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn check(engine: &MagicEngine) {
    check_permanent(engine, MOUNTAIN, A, true);
    check_permanent(engine, ISLAND, B, true);
    knight::object_in(engine, None, ZoneKind::Exile, BEARS);
    knight::object_in(engine, None, ZoneKind::Exile, SHOCK);
    knight::object_in(engine, Some(A), ZoneKind::Graveyard, SPELL);
    for player in [A, B] {
        assert!(common::region(engine, player, ZoneKind::Library).is_empty());
    }
}

#[test]
fn both_roots_cast_reveal_enter_tapped_and_exile() {
    let engine = game(
        include_str!("clear_the_land.jsonl"),
        vec![
            (SPELL, A, ZoneKind::Hand),
            (FOREST, A, ZoneKind::Battlefield),
            (FOREST, A, ZoneKind::Battlefield),
            (FOREST, A, ZoneKind::Battlefield),
            (MOUNTAIN, A, ZoneKind::Library),
            (BEARS, A, ZoneKind::Library),
            (ISLAND, B, ZoneKind::Library),
            (SHOCK, B, ZoneKind::Library),
        ],
    );
    for viewer in [A, B] {
        let mut root = knight::root_with_graph(&engine, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
        let mut id = 1000;
        knight::tap_mana(&mut root, &mut id, A, FOREST, 3);
        cast(&mut root, SPELL, &mut id);
        knight::resolve(&mut root, &mut id);
        check(&root);
        for player in [A, B] {
            check(&knight::root(&root, player).unwrap());
        }
    }
}
