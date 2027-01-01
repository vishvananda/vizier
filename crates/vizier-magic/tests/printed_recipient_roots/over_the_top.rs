//! Rebuild the public order after simultaneous entry from either seat.
use crate::public_reveal::{A, B, BEARS, MOUNTAIN, SHOCK, cast, check_permanent, game};
use crate::{common, knight};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, SimulationError};

const SPELL: &str = "b82d8bdf-e292-490a-aee7-d830cc2c29df";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const AXE: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const GATE: &str = "ad1712d8-809f-410c-8b91-ffe6fb8a69a1";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn waiting() -> MagicEngine {
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (MEMNITE, A, ZoneKind::Battlefield),
        (THOPTER, A, ZoneKind::Battlefield),
        (AXE, A, ZoneKind::Battlefield),
        (THOPTER, B, ZoneKind::Battlefield),
        (BEARS, A, ZoneKind::Library),
        (SHOCK, A, ZoneKind::Library),
        (BOLT, A, ZoneKind::Library),
        (GATE, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 7));
    let mut engine = game(include_str!("over_the_top.jsonl"), rows);
    let mut id = 1000;
    for player in [A, B] {
        knight::root_with_graph(&engine, player, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
    }
    knight::tap_mana(&mut engine, &mut id, A, MOUNTAIN, 7);
    cast(&mut engine, SPELL, &mut id);
    assert!(matches!(
        common::pass(&mut engine, &mut id),
        MagicOutcome::Committed(_)
    ));
    // The permanents enter before the owner orders the other cards.
    assert!(matches!(
        common::pass(&mut engine, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(engine.pending_object_group_decision().is_some());
    engine
}

fn finish(engine: &mut MagicEngine) {
    check_permanent(engine, BEARS, A, false);
    check_permanent(engine, GATE, B, true);
    let choice = engine.pending_object_group_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (A, A));
    assert!(choice.ordered);
    let shock = knight::object_in(engine, Some(A), ZoneKind::Library, SHOCK);
    let bolt = knight::object_in(engine, Some(A), ZoneKind::Library, BOLT);
    let mut id = engine.pending_command_id().unwrap().0;
    let before = engine.state().canonical_hash();
    let invalid = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: vec![shock, shock],
    };
    assert!(matches!(
        common::submit(engine, &mut id, A, invalid),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state().canonical_hash(), before);
    let command = choice.choose(vec![shock, bolt]).unwrap();
    let outcome = common::issued(engine, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for viewer in [A, B] {
        let root = knight::root(engine, viewer).unwrap();
        let graveyard = ZoneKind::Graveyard;
        let expected =
            [BOLT, SHOCK, SPELL].map(|oracle| knight::object_in(&root, Some(A), graveyard, oracle));
        assert_eq!(common::region(&root, A, graveyard), expected);
        assert!(common::region(&root, viewer, ZoneKind::Library).is_empty());
    }
}

#[test]
fn revealed_cards_order_is_public_and_only_the_owner_can_answer() {
    let engine = waiting();
    for viewer in [A, B] {
        let mut root = knight::root_with_graph(&engine, viewer, |graph| {
            let pending = graph.pending_object_group.as_ref().unwrap();
            assert_eq!(pending.decision_player, A);
            assert!(pending.ordered);
            assert_eq!((pending.minimum, pending.maximum), (2, 2));
            assert_eq!(graph.visible_library.len(), 2);
            for row in &graph.visible_library {
                assert_eq!(row.owner, A);
                assert!(pending.candidates.contains(&row.handle));
            }
        })
        .unwrap();
        if viewer == A {
            finish(&mut root);
        } else {
            let pending = root.pending_object_group_decision().unwrap();
            assert_eq!((pending.player, pending.authority), (A, A));
        }
        let bad = knight::root_with_graph(&engine, viewer, |graph| {
            graph.pending_object_group.as_mut().unwrap().ordered = false;
        });
        assert!(matches!(bad, Err(SimulationError::InvalidObservation)));
    }
}
