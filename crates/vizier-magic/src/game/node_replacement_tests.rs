//! A node-lowered replacement effect modifies its event as it happens and
//! is not a trigger (rule 614.1). An entry replacement applies as the
//! permanent enters and reads the game before it enters (rule 614.12).
//! "Enters with counters" places them as it enters (rule 614.1c). A
//! prevention shield stops the next damage dealt to its recipient
//! (rules 615.1 and 615.7).

use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, move_to_zone, object_in,
    oracle_fixture_pack,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{MagicCommand, MagicEngine, Target};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const CARD: &str = "00000000-0000-4000-8000-00000000a301";
const SECOND: &str = "00000000-0000-4000-8000-00000000a302";

fn card(oracle: &str, type_line: &str, text: &str) -> serde_json::Value {
    let mut card = serde_json::json!({
        "oracle_id": oracle, "name": format!("Replacement {oracle}"), "layout": "normal",
        "mana_cost": "{0}", "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    if type_line.starts_with("Creature") {
        card["power"] = "1".into();
        card["toughness"] = "1".into();
    }
    card
}

/// A game in the first player's main phase. The first player's deck holds
/// the first card, then the second card, alternately; the second player's
/// holds bears. Both players draw `opening_hand` cards.
fn game(seed: u8, cards: &[serde_json::Value], opening_hand: usize) -> (MagicEngine, Driver) {
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let lines = cards
        .iter()
        .map(ToString::to_string)
        .chain([bears.to_owned()])
        .collect::<Vec<_>>()
        .join("\n");
    let oracles = [CARD, SECOND];
    let deck = (0..40)
        .map(|index| oracles[index % cards.len()])
        .collect::<Vec<_>>();
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([seed; 16]),
        oracle_fixture_pack(&lines),
        &deck,
        &[BEARS; 40],
        opening_hand,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn permanent(engine: &MagicEngine, object: ObjectId) -> &PermanentState {
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(object).expect("object").role
    else {
        panic!("not a permanent");
    };
    permanent
}

/// Put a card from `player`'s hand onto the battlefield, as a test setup
/// that is not a play.
fn put_onto_battlefield(engine: &mut MagicEngine, player: PlayerId, oracle: &str) -> ObjectId {
    let object = object_in(engine, Some(player), ZoneKind::Hand, oracle);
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
            base_controller: player,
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

/// Play the land in hand and return the permanent it became.
fn play_land(engine: &mut MagicEngine, driver: &mut Driver) -> ObjectId {
    let before = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let land = object_in(engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.commit(engine, PLAYER, MagicCommand::PlayLand { object: land });
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| !before.contains(object))
        .expect("the land that entered")
}

/// "This land enters tapped." replaces the entry, so the land is never
/// untapped on the battlefield (rule 614.1c).
#[test]
fn a_land_that_enters_tapped_enters_tapped() {
    let cards = [card(CARD, "Land", "This land enters tapped.")];
    let (mut engine, mut driver) = game(21, &cards, 3);
    let land = play_land(&mut engine, &mut driver);
    assert!(permanent(&engine, land).tapped);
}

/// The condition counts the lands before the land enters (rule 614.12):
/// the entering land is not one of the "other" lands, and it enters
/// untapped only when two others are already there.
#[test]
fn a_conditional_land_enters_untapped_only_when_its_condition_holds() {
    let text = "This land enters tapped unless you control two or more other lands.";
    let cards = [card(CARD, "Land", text)];
    for (seed, others, tapped) in [(22, 0, true), (23, 1, true), (24, 2, false), (25, 3, false)] {
        let (mut engine, mut driver) = game(seed, &cards, 6);
        for _ in 0..others {
            put_onto_battlefield(&mut engine, PLAYER, CARD);
        }
        let land = play_land(&mut engine, &mut driver);
        assert_eq!(
            permanent(&engine, land).tapped,
            tapped,
            "{others} other lands"
        );
    }
}

/// The exception reads each player's life as the land enters.
#[test]
fn a_land_that_enters_tapped_unless_a_player_has_low_life_reads_the_game() {
    let text = "This land enters tapped unless a player has 13 or less life.";
    let cards = [card(CARD, "Land", text)];
    let (mut engine, mut driver) = game(26, &cards, 3);
    let land = play_land(&mut engine, &mut driver);
    assert!(permanent(&engine, land).tapped);
}

fn power(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .current_characteristics(object)
        .expect("characteristics")
        .power
        .expect("power")
        .get()
}

/// "Enters with two +1/+1 counters" places them as the creature enters
/// (rule 614.1c), so it is never a 1/1 on the battlefield.
#[test]
fn a_creature_that_enters_with_counters_has_them_as_it_enters() {
    let cards = [card(
        CARD,
        "Creature — Bear",
        "This creature enters with two +1/+1 counters on it.",
    )];
    let (mut engine, mut driver) = game(27, &cards, 2);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CARD);
    assert_eq!(power(&engine, creature), 3);
}

/// "Prevent the next 2 damage that would be dealt to target creature this
/// turn" stops the first 2 damage and no more (rule 615.7).
#[test]
fn a_prevention_shield_stops_the_next_damage() {
    let cards = [
        card(
            CARD,
            "Instant",
            "Prevent the next 2 damage that would be dealt to target creature this turn.",
        ),
        card(
            SECOND,
            "Sorcery",
            "This spell deals 3 damage to target creature.",
        ),
    ];
    let (mut engine, mut driver) = game(28, &cards, 2);
    let bears = put_onto_battlefield(&mut engine, OPPONENT, BEARS);
    let shield = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.cast_target(&mut engine, PLAYER, shield, Target::Object(bears));
    driver.resolve(&mut engine);
    let damage = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SECOND);
    driver.cast_target(&mut engine, PLAYER, damage, Target::Object(bears));
    driver.resolve(&mut engine);
    // The shield prevented 2 of the 3 damage, so the bears (2/2) live with
    // 1 damage marked.
    let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    assert_eq!(permanent(&engine, bears).damage.marked.get(), 1);
}

/// "If that creature would die this turn, exile it instead" replaces the
/// death the spell's own damage causes (rule 614.1a): the creature goes to
/// exile and not to the graveyard.
#[test]
fn a_dying_creature_is_exiled_instead() {
    let cards = [card(
        CARD,
        "Sorcery",
        "This spell deals 3 damage to target creature. If that creature would die this turn, exile it instead.",
    )];
    let (mut engine, mut driver) = game(29, &cards, 2);
    let bears = put_onto_battlefield(&mut engine, OPPONENT, BEARS);
    let graveyard = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(OPPONENT)))
        .len();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, CARD);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(OPPONENT)))
            .len(),
        graveyard
    );
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .is_empty()
    );
}
