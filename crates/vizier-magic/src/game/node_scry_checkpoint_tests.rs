//! A target's completed destruction precedes the scry inspection (rule 608.2c).
use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, game, put_bears_onto_the_battlefield,
};
use super::test_support::{BEARS, assert_recipient_roots, object_in};
use crate::state::ZoneKind;
use crate::{MagicOutcome, Target};

#[test]
fn destruction_then_scry_keeps_both_recipient_checkpoints() {
    let (mut engine, mut driver) = game(
        "Destroy target creature with power 2 or greater. Scry 2.",
        1,
    );
    put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bear));
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("{outcome:?}")
    };
    assert_recipient_roots(&engine);
    let retained = engine
        .state
        .last_known
        .latest_for(bear)
        .expect("destroyed target");
    let mut forged = engine.clone();
    std::sync::Arc::make_mut(&mut forged.state.last_known).edit(retained, |snapshot| {
        snapshot.characteristics.power = Some(vizier_core::CheckedI64::new(1));
    });
    assert!(
        forged
            .semantic_reference_graph(PLAYER)
            .map_or(true, |graph| graph.pending_object_group.is_none())
    );
    driver.checkpoint(&engine);
    let command = choice.choose(choice.candidates.clone()).unwrap();
    driver.commit(&mut engine, PLAYER, command);
    assert_recipient_roots(&engine);
}
