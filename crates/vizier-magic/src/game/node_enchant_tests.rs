//! A node-lowered enchant ability: the Aura spell targets the host its
//! enchant ability names (rules 303.4a and 702.5a), enters attached to it
//! (rule 608.3b), and goes to its owner's graveyard when it no longer
//! enchants a legal object (rule 704.5m).

use super::test_support::Driver;
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const AURA: &str = "Generic Node Aura";
const HOST: &str = "Generic Node Host";
const LAND: &str = "Forest";
const DESTROY: &str = "Generic Node Destroy";

/// A puzzle with the Aura and a destroy spell in the first player's hand,
/// a creature for each player and the opponent's land on the battlefield,
/// and cards to draw.
fn game(seed: u8, aura: &str) -> MagicEngine {
    let card = |suffix: &str, name: &str, type_line: &str, text: &str| {
        let mut card = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-0000000{suffix}"), "name": name,
            "layout": "normal", "mana_cost": "{0}", "type_line": type_line,
            "oracle_text": text,
        });
        if type_line.starts_with("Creature") {
            card["power"] = "2".into();
            card["toughness"] = "2".into();
        }
        if type_line.ends_with("Aura") {
            card["keywords"] = serde_json::json!(["Enchant"]);
        }
        card.to_string()
    };
    let lines = [
        card("0a301", AURA, "Enchantment — Aura", aura),
        card("0a302", HOST, "Creature — Bird", ""),
        card("0a303", LAND, "Basic Land — Forest", ""),
        card("0a304", DESTROY, "Instant", "Destroy target creature."),
    ]
    .join("\n");
    let pack = CardPack::from_json_lines(&lines).expect("pack");
    let id = |name| pack.id_for_name(name).expect("definition");
    let place = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(id(AURA), PLAYER, ZoneKind::Hand),
        place(id(DESTROY), PLAYER, ZoneKind::Hand),
        place(id(HOST), PLAYER, ZoneKind::Battlefield),
        place(id(HOST), OPPONENT, ZoneKind::Battlefield),
        place(id(LAND), OPPONENT, ZoneKind::Battlefield),
    ];
    for owner in [PLAYER, OPPONENT] {
        for _ in 0..3 {
            cards.push(place(id(HOST), owner, ZoneKind::Library));
        }
    }
    MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle")
}

fn named(engine: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("object")
}

/// The creature `controller` controls.
fn host(engine: &MagicEngine, controller: PlayerId) -> ObjectId {
    let definition = engine.pack.id_for_name(HOST).expect("definition");
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(definition)
                && engine
                    .current_characteristics(*object)
                    .is_ok_and(|current| current.controller == Some(controller))
        })
        .expect("host")
}

fn hand(engine: &MagicEngine, player: PlayerId) -> usize {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .len()
}

/// Cast a free spell from the first player's hand at a target and let it
/// resolve.
fn cast(engine: &mut MagicEngine, driver: &mut Driver, name: &str, target: ObjectId) {
    let object = named(engine, ZoneKind::Hand, Some(PLAYER), name);
    driver.cast_target(engine, PLAYER, object, Target::Object(target));
    for _ in 0..2 {
        driver.pass_holder(engine);
    }
}

/// The Aura spell targets a creature and enters attached to it. When the
/// creature dies, the Aura goes to its owner's graveyard.
#[test]
fn an_aura_enters_attached_to_its_target_and_leaves_with_it() {
    let mut engine = game(31, "Enchant creature");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let host = host(&engine, OPPONENT);
    cast(&mut engine, &mut driver, AURA, host);
    let aura = named(&engine, ZoneKind::Battlefield, None, AURA);
    assert_eq!(engine.rules_query().attached_object(aura), Some(host));
    cast(&mut engine, &mut driver, DESTROY, host);
    named(&engine, ZoneKind::Graveyard, Some(PLAYER), AURA);
}

/// "Enchant creature" restricts the Aura spell's target: a land is not a
/// legal target (rule 702.5a).
#[test]
fn an_aura_cannot_target_what_its_enchant_ability_excludes() {
    let mut engine = game(32, "Enchant creature");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let land = named(&engine, ZoneKind::Battlefield, None, LAND);
    let aura = named(&engine, ZoneKind::Hand, Some(PLAYER), AURA);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: aura },
        String::new(),
    );
    let crate::MagicOutcome::Suspended(pending) = outcome else {
        panic!("{outcome:?}")
    };
    let host = host(&engine, OPPONENT);
    assert!(pending.choose_single(Target::Object(land)).is_none());
    assert!(pending.choose_single(Target::Object(host)).is_some());
}

/// An Aura with a triggered ability lowers both lines: it enters attached
/// and its trigger draws a card.
#[test]
fn an_aura_with_an_enters_trigger_draws_as_it_attaches() {
    let mut engine = game(33, "Enchant creature\nWhen this Aura enters, draw a card.");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let host = host(&engine, OPPONENT);
    let before = hand(&engine, PLAYER);
    cast(&mut engine, &mut driver, AURA, host);
    driver.resolve(&mut engine);
    let aura = named(&engine, ZoneKind::Battlefield, None, AURA);
    assert_eq!(engine.rules_query().attached_object(aura), Some(host));
    // The Aura left the hand and the trigger drew one card.
    assert_eq!(hand(&engine, PLAYER), before);
}

/// "Enchant creature you control" names the Aura's controller: the Aura
/// can target only that player's creatures, and it stays attached to one
/// (rules 303.4d and 704.5m).
#[test]
fn an_aura_that_enchants_a_creature_you_control_stays_attached() {
    let mut engine = game(34, "Enchant creature you control");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    // Node lowering, unlike the matchers, emits the general predicate.
    let definition = engine.pack.id_for_name(AURA).expect("definition");
    let spell = engine
        .pack
        .aura_spell_ability_definition(definition)
        .expect("Aura spell");
    assert!(
        matches!(
            spell.targets[0].predicate,
            vizier_content_magic::TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                ..
            }
        ),
        "{:?}",
        spell.targets
    );
    let (own, other) = (host(&engine, PLAYER), host(&engine, OPPONENT));
    let aura = named(&engine, ZoneKind::Hand, Some(PLAYER), AURA);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: aura },
        String::new(),
    );
    let crate::MagicOutcome::Suspended(pending) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(pending.choose_single(Target::Object(other)).is_none());
    let command = pending
        .choose_single(Target::Object(own))
        .expect("legal target");
    driver.commit(&mut engine, PLAYER, command);
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
    }
    let aura = named(&engine, ZoneKind::Battlefield, None, AURA);
    assert_eq!(engine.rules_query().attached_object(aura), Some(own));
}
