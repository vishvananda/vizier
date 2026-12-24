//! A node-lowered target group: the body reads the group's still-legal
//! targets as one set, so the chosen targets are affected together and an
//! empty "up to" group affects nothing.

use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, count, game, put_bears_onto_the_battlefield,
};
use super::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target, TargetSelection};
use vizier_core::ObjectId;

/// A game whose battlefield holds three bears: two the opponent controls
/// and one the player controls. The opponent owns all three.
fn board(text: &str) -> (MagicEngine, Driver, Vec<ObjectId>) {
    let (mut engine, driver) = game(text, 3);
    for controller in [OPPONENT, OPPONENT, PLAYER] {
        put_bears_onto_the_battlefield(&mut engine, controller);
    }
    let bears = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(bears.len(), 3);
    (engine, driver, bears)
}

/// Cast the spell, choose `targets` for its one group and resolve it.
fn cast_choosing(engine: &mut MagicEngine, driver: &mut Driver, targets: &[ObjectId]) {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let command = MagicCommand::CastSpell { object: spell };
    let MagicOutcome::Suspended(decision) = driver.submit(engine, PLAYER, command, String::new())
    else {
        panic!("target decision");
    };
    let group = &decision.groups[0];
    assert_eq!(group.legal_targets.len(), 3);
    let choice = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: targets.iter().copied().map(Target::Object).collect(),
            divisions: Vec::new(),
        }],
    };
    driver.commit(engine, PLAYER, choice);
    driver.resolve(engine);
}

fn on_battlefield(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .contains(&object)
}

#[test]
fn up_to_two_targets_destroys_each_chosen_target() {
    let (mut engine, mut driver, bears) = board("Destroy up to two target creatures.");
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    cast_choosing(&mut engine, &mut driver, &bears[..2]);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 2);
    assert!(on_battlefield(&engine, bears[2]));
}

/// "Up to" lets the caster choose no target; the spell resolves and
/// affects nothing.
#[test]
fn an_empty_target_group_affects_nothing() {
    let (mut engine, mut driver, bears) = board("Destroy up to two target creatures.");
    cast_choosing(&mut engine, &mut driver, &[]);
    assert!(bears.iter().all(|bears| on_battlefield(&engine, *bears)));
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 1);
}

/// Each chosen creature returns to its owner's hand, including the one the
/// player controls.
#[test]
fn exactly_two_targets_return_to_their_owners_hand() {
    let (mut engine, mut driver, bears) =
        board("Return two target creatures to their owners' hands.");
    let hand = count(&engine, OPPONENT, ZoneKind::Hand);
    cast_choosing(&mut engine, &mut driver, &bears[1..]);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Hand), hand + 2);
    assert!(on_battlefield(&engine, bears[0]));
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(&engine.state.objects().get(object).unwrap().role,
        crate::state::ObjectRole::Permanent(permanent) if permanent.tapped)
}

#[test]
fn tapping_a_group_never_repeats_the_following_draw() {
    for n in 0..=2 {
        let (mut engine, mut driver, bears) = board("Tap up to two target creatures. Draw a card.");
        let hand = count(&engine, PLAYER, ZoneKind::Hand);
        cast_choosing(&mut engine, &mut driver, &bears[..n]);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
        for (i, object) in bears.iter().enumerate() {
            assert_eq!(tapped(&engine, *object), i < n);
        }
        super::test_support::assert_recipient_roots(&engine);
    }
}

#[test]
fn a_second_untap_set_reads_the_controller_of_each_creature() {
    let (mut engine, mut driver, bears) =
        board("Tap all creatures. Untap all creatures you control.");
    super::node_spell_sequence_tests::cast(&mut engine, &mut driver);
    for object in bears {
        assert_eq!(
            tapped(&engine, object),
            engine.controller(object) == Some(OPPONENT)
        );
    }
    super::test_support::assert_recipient_roots(&engine);
}
