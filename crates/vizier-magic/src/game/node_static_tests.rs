//! A node-lowered static ability: its effect applies while its source is
//! on the battlefield (rule 604.1), to the objects that match it at each
//! moment (rule 611.3). A permanent that enters later is affected, and the
//! effect ends as its source leaves.

use super::node_spell_sequence_tests::{OPPONENT, PLAYER};
use super::test_support::{BEARS, CARDS, Driver, engine_with_cardpack_and_opening, object_in};
use super::test_support::{move_to_zone, oracle_fixture_pack};
use crate::MagicEngine;
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000a201";

/// A game in the first player's main phase. The first player's deck holds
/// only a 1/1 creature with `text`; the second player's holds bears.
fn game(seed: u8, text: &str) -> MagicEngine {
    let source = serde_json::json!({
        "oracle_id": SOURCE, "name": "Static Probe", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": text,
        "power": "1", "toughness": "1", "keywords": [],
    });
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = oracle_fixture_pack(&format!("{source}\n{bears}"));
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([seed; 16]), pack, &[SOURCE; 40], &[BEARS; 40], 4);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    engine
}

/// Put `object` onto the battlefield under `controller`'s control. The
/// permanent is a new object (rule 400.7), which this returns.
fn enter(engine: &mut MagicEngine, object: ObjectId, controller: PlayerId) -> ObjectId {
    let before = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        object,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        7,
    );
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| !before.contains(object))
        .expect("the permanent that entered")
}

/// Bears from the opponent's hand enter the battlefield under
/// `controller`'s control.
fn bears_for(engine: &mut MagicEngine, controller: PlayerId) -> ObjectId {
    let bears = object_in(engine, Some(OPPONENT), ZoneKind::Hand, BEARS);
    enter(engine, bears, controller)
}

fn power_toughness(engine: &MagicEngine, object: ObjectId) -> (i64, i64) {
    let current = engine.current_characteristics(object).expect("creature");
    (
        current.power.expect("power").get(),
        current.toughness.expect("toughness").get(),
    )
}

/// The source leaves the battlefield for its owner's graveyard.
fn leaves(engine: &mut MagicEngine, source: ObjectId) {
    move_to_zone(
        engine,
        source,
        ZoneKind::Graveyard,
        Some(PLAYER),
        ObjectRole::ZoneCard,
        8,
    );
}

/// An anthem applies to the controller's creatures and not the opponent's,
/// to a creature that enters later, and only while its source is on the
/// battlefield.
#[test]
fn an_anthem_applies_to_the_controllers_creatures_while_its_source_is_on_the_battlefield() {
    let mut engine = game(1, "Creatures you control get +1/+1.");
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let own = bears_for(&mut engine, PLAYER);
    let opposing = bears_for(&mut engine, OPPONENT);
    // Before the source enters nothing applies.
    assert_eq!(power_toughness(&engine, own), (2, 2));
    let source = enter(&mut engine, source, PLAYER);
    assert_eq!(power_toughness(&engine, source), (2, 2));
    assert_eq!(power_toughness(&engine, own), (3, 3));
    assert_eq!(power_toughness(&engine, opposing), (2, 2));
    // A creature that enters later is affected (rule 611.3).
    let later = bears_for(&mut engine, PLAYER);
    assert_eq!(power_toughness(&engine, later), (3, 3));
    // The effect stops with its source.
    leaves(&mut engine, source);
    assert_eq!(power_toughness(&engine, own), (2, 2));
    assert_eq!(power_toughness(&engine, later), (2, 2));
    assert_eq!(power_toughness(&engine, opposing), (2, 2));
}

/// "Other" leaves the source out, and "your opponents control" reaches only
/// the other side.
#[test]
fn other_and_opposing_anthems_choose_their_creatures() {
    let mut engine = game(2, "Other creatures you control get +2/+0.");
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let source = enter(&mut engine, source, PLAYER);
    let own = bears_for(&mut engine, PLAYER);
    let opposing = bears_for(&mut engine, OPPONENT);
    assert_eq!(power_toughness(&engine, source), (1, 1));
    assert_eq!(power_toughness(&engine, own), (4, 2));
    assert_eq!(power_toughness(&engine, opposing), (2, 2));

    let mut engine = game(3, "Creatures your opponents control get -1/-1.");
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let source = enter(&mut engine, source, PLAYER);
    let own = bears_for(&mut engine, PLAYER);
    let opposing = bears_for(&mut engine, OPPONENT);
    assert_eq!(power_toughness(&engine, source), (1, 1));
    assert_eq!(power_toughness(&engine, own), (2, 2));
    assert_eq!(power_toughness(&engine, opposing), (1, 1));
}

/// A keyword granted to the controller's creatures applies to a creature
/// that enters later and ends with the source.
#[test]
fn a_keyword_grant_applies_to_the_controllers_creatures() {
    let mut engine = game(4, "Creatures you control have flying.");
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let own = bears_for(&mut engine, PLAYER);
    let opposing = bears_for(&mut engine, OPPONENT);
    assert!(!engine.object_has_keyword(own, "Flying"));
    let source = enter(&mut engine, source, PLAYER);
    assert!(engine.object_has_keyword(own, "Flying"));
    assert!(engine.object_has_keyword(source, "Flying"));
    assert!(!engine.object_has_keyword(opposing, "Flying"));
    let later = bears_for(&mut engine, PLAYER);
    assert!(engine.object_has_keyword(later, "Flying"));
    leaves(&mut engine, source);
    assert!(!engine.object_has_keyword(own, "Flying"));
    assert!(!engine.object_has_keyword(later, "Flying"));
}

/// A bonus and a keyword together reach the other creatures of one type.
#[test]
fn a_bonus_and_a_keyword_apply_to_a_creature_type() {
    let mut engine = game(
        5,
        "Other Elf creatures you control get +1/+1 and have trample.",
    );
    let first = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let source = enter(&mut engine, first, PLAYER);
    let second = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let elf = enter(&mut engine, second, PLAYER);
    // Bears are not Elves.
    let bears = bears_for(&mut engine, PLAYER);
    assert_eq!(power_toughness(&engine, elf), (2, 2));
    assert!(engine.object_has_keyword(elf, "Trample"));
    assert_eq!(power_toughness(&engine, source), (2, 2));
    assert_eq!(power_toughness(&engine, bears), (2, 2));
    assert!(!engine.object_has_keyword(bears, "Trample"));
    // Each Elf is another creature to the other: both are affected, and a
    // lone source is not.
    leaves(&mut engine, elf);
    assert_eq!(power_toughness(&engine, source), (1, 1));
    assert!(!engine.object_has_keyword(source, "Trample"));
}

/// "Can't block" removes the source from the creatures that may block an
/// attacker (rule 509.1b); other creatures still may.
#[test]
fn a_creature_that_cannot_block_does_not_block() {
    let mut engine = game(6, "This creature can't block.");
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
    let source = enter(&mut engine, source, PLAYER);
    let own = bears_for(&mut engine, PLAYER);
    let attacker = bears_for(&mut engine, OPPONENT);
    assert!(!engine.can_block_attacker(source, attacker));
    assert!(engine.can_block_attacker(own, attacker));
    leaves(&mut engine, source);
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, SOURCE);
    let source = enter(&mut engine, source, PLAYER);
    assert!(!engine.can_block_attacker(source, attacker));
}
