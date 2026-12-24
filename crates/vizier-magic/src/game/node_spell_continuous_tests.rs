//! A node-lowered continuous effect: the spell captures the affected
//! creature and its values as it resolves, and the effect lasts until end
//! of turn (rule 611.2).

use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, game, put_bears_onto_the_battlefield,
};
use super::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::ObjectId;

/// A game with one bears for each of `controllers`.
fn board(
    text: &str,
    controllers: &[vizier_core::PlayerId],
) -> (MagicEngine, Driver, Vec<ObjectId>) {
    let (mut engine, driver) = game(text, 4);
    for controller in controllers {
        put_bears_onto_the_battlefield(&mut engine, *controller);
    }
    let bears = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    (engine, driver, bears)
}

fn cast_targeting(engine: &mut MagicEngine, driver: &mut Driver, target: ObjectId) {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let command = MagicCommand::CastSpell { object: spell };
    let MagicOutcome::Suspended(decision) = driver.submit(engine, PLAYER, command, String::new())
    else {
        panic!("target decision");
    };
    let choice = decision
        .choose_single(Target::Object(target))
        .expect("legal target");
    driver.commit(engine, PLAYER, choice);
    driver.resolve(engine);
}

fn power_toughness(engine: &MagicEngine, object: ObjectId) -> (i64, i64) {
    let current = engine.current_characteristics(object).expect("creature");
    (
        current.power.expect("power").get(),
        current.toughness.expect("toughness").get(),
    )
}

#[test]
fn a_targeted_pump_changes_the_creature_until_end_of_turn() {
    let (mut engine, mut driver, bears) =
        board("Target creature gets +2/+2 until end of turn.", &[OPPONENT]);
    assert_eq!(power_toughness(&engine, bears[0]), (2, 2));
    cast_targeting(&mut engine, &mut driver, bears[0]);
    assert_eq!(power_toughness(&engine, bears[0]), (4, 4));
}

#[test]
fn a_pump_and_keyword_grant_change_one_creature() {
    let (mut engine, mut driver, bears) = board(
        "Target creature gets +2/+0 and gains first strike until end of turn.",
        &[OPPONENT],
    );
    assert!(!engine.object_has_keyword(bears[0], "First strike"));
    cast_targeting(&mut engine, &mut driver, bears[0]);
    assert_eq!(power_toughness(&engine, bears[0]), (4, 2));
    assert!(engine.object_has_keyword(bears[0], "First strike"));
}

/// Each creature the controller controls as the spell resolves gets the
/// bonus; the opponent's does not.
#[test]
fn a_set_pump_changes_each_creature_the_controller_controls() {
    let (mut engine, mut driver, bears) = board(
        "Creatures you control get +1/+1 until end of turn.",
        &[PLAYER, PLAYER, OPPONENT],
    );
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    for bear in &bears {
        let expected = if engine.controller(*bear) == Some(PLAYER) {
            (3, 3)
        } else {
            (2, 2)
        };
        assert_eq!(power_toughness(&engine, *bear), expected);
    }
    // The affected set was locked as the spell resolved (rule 611.2c): a
    // creature that arrives later is unchanged.
    put_bears_onto_the_battlefield(&mut engine, PLAYER);
    let arrived = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| !bears.contains(object))
        .expect("arrived bears");
    assert_eq!(power_toughness(&engine, arrived), (2, 2));
}
