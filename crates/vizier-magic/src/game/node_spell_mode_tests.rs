//! A node-lowered modal spell: the caster chooses its modes as it is cast,
//! each chosen mode announces its own targets, and resolution performs the
//! chosen modes in printed order (rule 700.2).

use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, count, game, put_bears_onto_the_battlefield,
};
use super::test_support::{Driver, object_in};
use crate::state::{ModeId, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target, TargetSelection};
use vizier_core::ObjectId;

/// A game whose battlefield holds two bears the opponent controls.
fn board(text: &str) -> (MagicEngine, Driver, Vec<ObjectId>) {
    let (mut engine, driver) = game(text, 3);
    for _ in 0..2 {
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    }
    let bears = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    (engine, driver, bears)
}

/// Cast the spell choosing `modes`, then choose `targets` for its one
/// target group when a chosen mode announces one, and resolve it.
fn cast_choosing(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    modes: Vec<ModeId>,
    targets: &[ObjectId],
) {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let command = MagicCommand::CastSpell { object: spell };
    let MagicOutcome::SuspendedModes(choice) =
        driver.submit(engine, PLAYER, command, String::new())
    else {
        panic!("mode decision");
    };
    let command = choice.choose_modes(modes).expect("legal modes");
    if targets.is_empty() {
        driver.commit(engine, PLAYER, command);
    } else {
        let MagicOutcome::Suspended(decision) =
            driver.submit(engine, PLAYER, command, String::new())
        else {
            panic!("target decision");
        };
        let choice = MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: decision.groups[0].id,
                targets: targets.iter().copied().map(Target::Object).collect(),
                divisions: Vec::new(),
            }],
        };
        driver.commit(engine, PLAYER, choice);
    }
    driver.resolve(engine);
}

fn battlefield(engine: &MagicEngine) -> usize {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .len()
}

const DESTROY_OR_DRAW: &str = "Choose one —\n• Destroy target creature.\n• Draw a card.";

#[test]
fn the_chosen_mode_alone_is_performed() {
    let (mut engine, mut driver, bears) = board(DESTROY_OR_DRAW);
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    cast_choosing(&mut engine, &mut driver, vec![ModeId(2)], &[]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
    assert_eq!(battlefield(&engine), bears.len());

    let (mut engine, mut driver, bears) = board(DESTROY_OR_DRAW);
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    cast_choosing(&mut engine, &mut driver, vec![ModeId(1)], &bears[..1]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand - 1);
    assert_eq!(battlefield(&engine), 1);
}

#[test]
fn both_chosen_modes_are_performed_in_printed_order() {
    let (mut engine, mut driver, bears) =
        board("Choose one or both —\n• Destroy target creature.\n• Draw a card.");
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    cast_choosing(
        &mut engine,
        &mut driver,
        vec![ModeId(1), ModeId(2)],
        &bears[1..],
    );
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
    assert_eq!(battlefield(&engine), 1);
}

/// A mode's target group is numbered within the mode, so its body reads
/// the group's legal targets as it does in a spell without modes.
#[test]
fn a_target_group_in_a_mode_reads_its_own_targets() {
    let (mut engine, mut driver, bears) =
        board("Choose one —\n• Draw a card.\n• Destroy up to two target creatures.");
    cast_choosing(&mut engine, &mut driver, vec![ModeId(2)], &bears);
    assert_eq!(battlefield(&engine), 0);
}
