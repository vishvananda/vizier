//! A node-lowered target whose filter the catalog's fixed forms cannot
//! express: legality evaluates the object predicate, with the spell's
//! controller as its input.

use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, count, game, put_bears_onto_the_battlefield,
};
use super::test_support::object_in;
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicOutcome, Target};

/// Only the opponent's bears is a legal target for "target creature you
/// don't control"; the spell destroys it.
#[test]
fn a_target_creature_you_do_not_control_excludes_your_own_creatures() {
    let (mut engine, mut driver) = game("Destroy target creature you don't control.", 2);
    put_bears_onto_the_battlefield(&mut engine, PLAYER);
    put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let theirs: Vec<_> = battlefield
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(OPPONENT))
        .collect();
    assert_eq!((battlefield.len(), theirs.len()), (2, 1));
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let command = MagicCommand::CastSpell { object: spell };
    let outcome = driver.submit(&mut engine, PLAYER, command, "cast".to_owned());
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    assert_eq!(
        decision.groups[0].legal_targets,
        [Target::Object(theirs[0])]
    );
    let choice = decision
        .choose_single(Target::Object(theirs[0]))
        .expect("legal target");
    driver.commit(&mut engine, PLAYER, choice);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 1);
    assert!(engine.controller(theirs[0]).is_none());
}
