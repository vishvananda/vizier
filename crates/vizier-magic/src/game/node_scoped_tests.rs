//! Node-lowered scoped, conditional and attached abilities: an ability
//! functions only in the zones its text names (rules 113.6 and 113.6b), a
//! static ability with a condition applies only while the condition holds
//! (rule 604.1), and an Equipment affects the creature it is attached to
//! (rule 301.5). Each test loads a card node lowering compiled and plays it
//! through the engine.

use super::test_support::{
    BEARS, CARDS, Driver, FOREST, move_to_zone, object_in, oracle_fixture_pack,
    setup_battlefield_with_pack,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const PROBE: &str = "00000000-0000-4000-8000-00000000a501";
const SWAMP: &str = "00000000-0000-4000-8000-00000000a502";
const COUNTER: &str = "00000000-0000-4000-8000-00000000a503";

fn card(oracle_id: &str, type_line: &str, text: &str, keywords: &[&str]) -> String {
    let mut card = serde_json::json!({
        "oracle_id": oracle_id, "name": format!("Scoped {oracle_id}"), "layout": "normal",
        "mana_cost": "{0}", "type_line": type_line, "oracle_text": text, "keywords": keywords,
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    card.to_string()
}

fn fixture(oracle: &str) -> &'static str {
    CARDS
        .lines()
        .find(|line| line.contains(oracle))
        .expect("fixture card")
}

/// The first player's creatures are on the battlefield, with the lands
/// that pay for them, and the second player's. The engine is in the first
/// player's main phase.
fn game(
    seed: u8,
    cards: &[String],
    first: &[&'static str],
    second: &[&'static str],
) -> (MagicEngine, Driver, Vec<ObjectId>, Vec<ObjectId>) {
    let mut lines = cards.to_vec();
    lines.push(fixture(FOREST).to_owned());
    lines.push(fixture(BEARS).to_owned());
    let pack = oracle_fixture_pack(&lines.join("\n"));
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId([seed; 16]), pack, first, second);
    driver.enter_main(&mut engine);
    (engine, driver, first, second)
}

/// The number of objects `player` owns in `zone`.
fn count(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> usize {
    match engine.rules_query().optional_location(zone, Some(player)) {
        Some(region) => engine.objects_in(region).len(),
        None => engine
            .objects_in(engine.location(zone, None))
            .iter()
            .filter(|object| engine.owner(**object) == Some(player))
            .count(),
    }
}

/// Return a permanent to its owner's hand and find it there.
fn to_hand(engine: &mut MagicEngine, object: ObjectId, oracle: &str, owner: PlayerId) -> ObjectId {
    move_to_zone(
        engine,
        object,
        ZoneKind::Hand,
        Some(owner),
        ObjectRole::ZoneCard,
        9,
    );
    object_in(engine, Some(owner), ZoneKind::Hand, oracle)
}

fn tap_lands(engine: &mut MagicEngine, driver: &mut Driver, lands: usize) {
    for _ in 0..lands {
        let ability = *engine
            .available_mana_abilities(PLAYER)
            .first()
            .expect("mana ability");
        driver.commit(
            engine,
            PLAYER,
            MagicCommand::ActivateManaAbility {
                activation: ability,
            },
        );
    }
}

fn power_toughness(engine: &MagicEngine, object: ObjectId) -> (i64, i64) {
    let current = engine.current_characteristics(object).expect("creature");
    (
        current.power.expect("power").get(),
        current.toughness.expect("toughness").get(),
    )
}

/// Cycling functions in the hand (rule 702.29a): paying its cost discards
/// the card, and the ability draws a card. It cannot be activated from the
/// battlefield.
#[test]
fn cycling_from_the_hand_draws_and_the_card_goes_to_the_graveyard() {
    let (mut engine, mut driver, first, _) = game(
        1,
        &[card(PROBE, "Creature — Beast", "Cycling {2}", &["Cycling"])],
        &[PROBE],
        &[BEARS],
    );
    let activate = |source| MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    // On the battlefield the ability does not function.
    let outcome = driver.submit(&mut engine, PLAYER, activate(first[0]), String::new());
    assert!(
        matches!(outcome, crate::MagicOutcome::Rejected(_)),
        "{outcome:?}"
    );
    driver.next_command += 1;

    let probe = to_hand(&mut engine, first[0], PROBE, PLAYER);
    tap_lands(&mut engine, &mut driver, 2);
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    let library = count(&engine, PLAYER, ZoneKind::Library);
    let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
    driver.commit(&mut engine, PLAYER, activate(probe));
    // The cost discards the card before the ability goes on the stack.
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand - 1);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Library), library - 1);
}

/// A conditional pump applies only while its condition holds (rule 604.1),
/// and is checked again as the board changes.
#[test]
fn a_conditional_pump_applies_only_while_its_condition_holds() {
    let (mut engine, _, first, _) = game(
        2,
        &[
            card(
                PROBE,
                "Creature — Beast",
                "This creature gets +1/+1 as long as you control a Swamp.",
                &[],
            ),
            card(SWAMP, "Basic Land — Swamp", "", &[]),
        ],
        &[PROBE, SWAMP],
        &[BEARS],
    );
    let (beast, swamp) = (first[0], first[1]);
    assert_eq!(power_toughness(&engine, beast), (3, 3));
    move_to_zone(
        &mut engine,
        swamp,
        ZoneKind::Graveyard,
        Some(PLAYER),
        ObjectRole::ZoneCard,
        9,
    );
    assert_eq!(power_toughness(&engine, beast), (2, 2));
}

/// "During your turn" applies on the controller's turn and not on another
/// player's.
#[test]
fn a_turn_condition_applies_on_the_controllers_turn_only() {
    let (mut engine, mut driver, first, _) = game(
        3,
        &[card(
            PROBE,
            "Creature — Beast",
            "During your turn, this creature has first strike.",
            &[],
        )],
        &[PROBE],
        &[BEARS],
    );
    assert!(engine.object_has_keyword(first[0], "First strike"));
    driver.finish_turn(&mut engine);
    assert!(!engine.object_has_keyword(first[0], "First strike"));
}

/// "This spell can't be countered" functions on the stack (rule 101.2): a
/// counterspell resolves without countering the spell. The same spell
/// without the sentence is countered.
#[test]
fn cant_be_countered_stops_a_counterspell() {
    for (text, countered) in [
        ("This spell can't be countered.\nDraw a card.", false),
        ("Draw a card.", true),
    ] {
        let (mut engine, mut driver, first, second) = game(
            4,
            &[
                card(PROBE, "Instant", text, &[]),
                card(COUNTER, "Instant", "Counter target spell.", &[]),
            ],
            &[PROBE],
            &[COUNTER],
        );
        let spell = to_hand(&mut engine, first[0], PROBE, PLAYER);
        let counter = to_hand(&mut engine, second[0], COUNTER, OPPONENT);
        let library = count(&engine, PLAYER, ZoneKind::Library);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: spell },
        );
        driver.commit(&mut engine, PLAYER, MagicCommand::PassPriority);
        let target = *engine.stack_objects().last().expect("the spell");
        driver.cast_target(&mut engine, OPPONENT, counter, Target::Object(target));
        while !engine.stack_objects().is_empty() {
            driver.resolve(&mut engine);
        }
        // The spell drew a card unless it was countered.
        let drawn = library - count(&engine, PLAYER, ZoneKind::Library);
        assert_eq!(drawn, usize::from(!countered), "{text}");
    }
}

/// An Equipment affects the creature it is attached to and no other
/// (rule 301.5).
#[test]
fn an_equipment_pumps_the_creature_it_is_attached_to() {
    let lines = [
        card(
            PROBE,
            "Artifact — Equipment",
            "Equipped creature gets +2/+0.",
            &[],
        ),
        card(SWAMP, "Creature — Bear", "", &[]),
    ]
    .join("\n");
    let pack = CardPack::from_json_lines(&lines).expect("pack");
    let id = |oracle: &str| pack.id_for_oracle(oracle).expect("definition");
    let place = |definition, zone, attached_to| PuzzleCard {
        definition,
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    };
    let cards = vec![
        place(id(SWAMP), ZoneKind::Battlefield, None),
        place(id(PROBE), ZoneKind::Battlefield, Some(0)),
        place(id(SWAMP), ZoneKind::Battlefield, None),
        place(id(SWAMP), ZoneKind::Library, None),
    ];
    let engine = MagicEngine::new_puzzle(
        MatchId([5; 16]),
        [5; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let creatures = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(SWAMP))
        .collect::<Vec<_>>();
    let mut powers = creatures
        .iter()
        .map(|creature| power_toughness(&engine, *creature))
        .collect::<Vec<_>>();
    powers.sort_unstable();
    assert_eq!(powers, [(2, 2), (4, 2)]);
}
