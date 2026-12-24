//! Typed turn queries observe earlier instructions and earlier spells (608.2c).
use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, cast, count, game, put_bears_onto_the_battlefield,
};
use super::test_support::{BEARS, assert_recipient_roots, object_in};
use crate::Target;
use crate::state::ZoneKind;

#[test]
fn life_gain_total_ignores_losses_and_other_players_across_roots() {
    let (mut engine, mut driver) = game(
        "You gain life equal to the amount of life you gained this turn.",
        1,
    );
    for (player, amount) in [(PLAYER, 2), (OPPONENT, 8), (PLAYER, -3), (PLAYER, 3)] {
        super::infusion::tests::change_life(&mut engine, &mut driver, player, amount);
    }
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    cast(&mut engine, &mut driver);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 27);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 28);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn damage_counts_the_target_players_draws_including_the_current_spell() {
    let (mut engine, mut driver) = game(
        "Target player draws two cards, then Sequence Probe deals damage to that player equal to the number of cards they've drawn this turn.",
        2,
    );
    for (hand, life) in [(4, 18), (6, 14)] {
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
        driver.resolve(&mut engine);
        assert_eq!(count(&engine, OPPONENT, ZoneKind::Hand), hand);
        assert_eq!(engine.player(OPPONENT).unwrap().life.get(), life);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_gain_changes_the_turn_flag_and_the_life_total() {
    for text in [
        "You gain 1 life. If you gained life this turn, draw a card.",
        "You gain 1 life. If you have 21 or more life, draw a card.",
    ] {
        let (mut engine, mut driver) = game(text, 1);
        cast(&mut engine, &mut driver);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), 21);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1, "{text}");
        assert_recipient_roots(&engine);
    }
    let (mut engine, mut driver) = game(
        "If you gained life this turn, draw a card. You gain 1 life.",
        2,
    );
    for life in [21, 22] {
        cast(&mut engine, &mut driver);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), life);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_death_counts_for_any_player_but_revolt_checks_the_previous_controller() {
    for (text, controller, expected_life, expected_hand) in [
        (
            "Destroy target creature. If a creature died this turn, you gain 3 life.",
            OPPONENT,
            23,
            0,
        ),
        (
            "Destroy target creature. If a permanent you controlled left the battlefield this turn, draw a card.",
            OPPONENT,
            20,
            0,
        ),
        (
            "Destroy target creature. If a permanent you controlled left the battlefield this turn, draw a card.",
            PLAYER,
            20,
            1,
        ),
    ] {
        let (mut engine, mut driver) = game(text, 1);
        put_bears_onto_the_battlefield(&mut engine, controller);
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), expected_life);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), expected_hand);
        assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), 1);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn next_turns_upkeep_draws_for_the_player_who_resolved_the_spell() {
    let (mut engine, mut driver) = game(
        "You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep.",
        1,
    );
    cast(&mut engine, &mut driver);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 21);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 0);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(OPPONENT));
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 0);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Hand), 1);
    assert_recipient_roots(&engine);
}
