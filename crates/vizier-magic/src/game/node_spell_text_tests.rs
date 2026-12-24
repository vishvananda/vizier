//! A text-changing effect respells the color words of a node-lowered
//! spell's object predicate (rule 612.2): the selection and its displayed
//! text change together.

use super::node_spell_sequence_tests::{OPPONENT, PLAYER, count, put_bears_onto_the_battlefield};
use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, object_in, oracle_fixture_pack,
};
use crate::state::{Color, TextWordSubstitution, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::MatchId;

const WIPE: &str = "00000000-0000-4000-8000-00000000a101";
const SHIFT: &str = "00000000-0000-4000-8000-00000000a102";

/// The first player holds the wipe and Color Shift; the opponent's two
/// green bears are on the battlefield.
fn game(text: &str) -> (MagicEngine, Driver) {
    let cards = [
        serde_json::json!({
            "oracle_id": WIPE, "name": "Wipe Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Sorcery", "oracle_text": text,
            "keywords": [],
        }),
        serde_json::json!({
            "oracle_id": SHIFT, "name": "Color Shift", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant",
            "oracle_text": "Change the text of target spell or permanent by replacing all instances of one color word with another.",
            "keywords": [],
        }),
    ]
    .map(|card| card.to_string());
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = oracle_fixture_pack(&format!("{}\n{}\n{bears}", cards[0], cards[1]));
    let deck: Vec<_> = [WIPE, SHIFT].into_iter().cycle().take(40).collect();
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"node-text-word01"),
        pack,
        &deck,
        &[BEARS; 40],
        7,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..2 {
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    }
    (engine, driver)
}

/// Cast the probe, respell `from` to `to` in it with Color Shift, and let
/// both resolve. A targeted probe targets the first bears.
fn cast_respelled(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    targeted: bool,
    from: Color,
    to: Color,
) {
    let wipe = object_in(engine, Some(PLAYER), ZoneKind::Hand, WIPE);
    if targeted {
        let bears = object_in(engine, None, ZoneKind::Battlefield, BEARS);
        driver.cast_target(engine, PLAYER, wipe, Target::Object(bears));
    } else {
        driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: wipe });
    }
    let wipe = object_in(engine, None, ZoneKind::Stack, WIPE);
    let shift = object_in(engine, Some(PLAYER), ZoneKind::Hand, SHIFT);
    driver.cast_target(engine, PLAYER, shift, Target::Object(wipe));
    driver.pass_holder(engine);
    let MagicOutcome::SuspendedTextWord(decision) = driver.pass_holder(engine) else {
        panic!("text-word decision");
    };
    let answer = decision
        .choose(TextWordSubstitution::Color { from, to })
        .expect("distinct colors");
    driver.commit(engine, PLAYER, answer);
    driver.resolve(engine);
}

#[test]
fn a_respelled_color_word_changes_which_creatures_a_wipe_destroys() {
    let (mut engine, mut driver) = game("Destroy all green creatures.");
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    cast_respelled(&mut engine, &mut driver, false, Color::Green, Color::Black);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );

    let (mut engine, mut driver) = game("Destroy all nongreen creatures.");
    cast_respelled(&mut engine, &mut driver, false, Color::Green, Color::Black);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 2);
}

/// The target is legal when chosen. The respelled predicate makes it
/// illegal, so the spell does not resolve (rule 608.2b).
#[test]
fn a_respelled_target_color_is_checked_on_resolution() {
    let (mut engine, mut driver) = game("Destroy target green creature.");
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    cast_respelled(&mut engine, &mut driver, true, Color::Green, Color::Black);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 2);
}
