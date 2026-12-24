//! Node-lowered regeneration shields, keyword actions, scry and surveil:
//! each does what its rule says (rules 701.19, 701.16, 701.34, 701.36,
//! 701.44, 701.22 and 701.25).

use super::test_support::{Driver, FOREST, object_in, oracle_fixture_pack};
use super::{MagicCommand, MagicEngine, MagicOutcome, Target};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const FILLER: &str = "00000000-0000-4000-8000-00000000c001";
const BODY: &str = "00000000-0000-4000-8000-00000000c002";
const DESTROY: &str = "00000000-0000-4000-8000-00000000c003";
const CINDER: &str = "00000000-0000-4000-8000-00000000c004";
const SHIELD: &str = "00000000-0000-4000-8000-00000000c005";
const SPELL: &str = "00000000-0000-4000-8000-00000000c006";
const SOLDIER: &str = "00000000-0000-4000-8000-00000000c007";
const COUNTER: &str = "00000000-0000-4000-8000-00000000c008";

fn card(oracle: &str, type_line: &str, text: &str) -> serde_json::Value {
    let mut card = serde_json::json!({
        "oracle_id": oracle, "name": format!("Generic Node {oracle}"), "layout": "normal",
        "mana_cost": "{0}", "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "3".into();
    }
    card
}

/// A game whose first player holds the last `hand` cards of `deck`, with
/// the rest as the library, top card last. Both players have filler
/// libraries.
fn game(
    seed: u8,
    cards: &[serde_json::Value],
    deck: &[&str],
    hand: usize,
) -> (MagicEngine, Driver) {
    let forest = super::test_support::CARDS
        .lines()
        .find(|line| line.contains(FOREST))
        .expect("forest");
    let mut lines = vec![
        card(FILLER, "Creature — Bear", "").to_string(),
        forest.to_owned(),
    ];
    lines.extend(cards.iter().map(ToString::to_string));
    let pack = oracle_fixture_pack(&lines.join("\n"));
    let opponent = [FILLER; 30];
    let compile = |deck: &[&str]| {
        deck.iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("definition"))
            .collect::<Vec<_>>()
    };
    let decks = [(PLAYER, compile(deck)), (OPPONENT, compile(&opponent))];
    let mut engine =
        MagicEngine::new_with_opening_hands(MatchId([seed; 16]), [seed; 32], pack, decks, hand)
            .expect("game");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

/// Cast the spell and pass priority until its resolution asks for an
/// object group, or finishes.
fn cast_until_decision(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    oracle: &str,
) -> MagicOutcome {
    let object = object_in(engine, Some(PLAYER), ZoneKind::Hand, oracle);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object });
    let stack = engine.location(ZoneKind::Stack, None);
    let mut outcome = driver.pass_holder(engine);
    for _ in 0..4 {
        if !matches!(outcome, MagicOutcome::Committed(_))
            || engine.objects_in(stack).is_empty()
            || engine.pending_object_choice_decision().is_some()
        {
            break;
        }
        outcome = driver.pass_holder(engine);
    }
    outcome
}

/// Answer one object choice of a suspended resolution with `object`, or
/// with the resolving spell, which ends a selection phase.
fn pick(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    outcome: MagicOutcome,
    object: Option<ObjectId>,
) -> MagicOutcome {
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("an object choice: {outcome:?}");
    };
    let command = decision
        .choose(object.unwrap_or(decision.source))
        .expect("legal choice");
    driver.checkpoint(engine);
    driver.submit(engine, PLAYER, command, String::new())
}

fn library(engine: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .to_vec()
}

fn zone_count(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> usize {
    engine.objects_in(engine.location(zone, Some(player))).len()
}

fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}

fn cast_and_resolve(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str) {
    let object = object_in(engine, Some(PLAYER), ZoneKind::Hand, oracle);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object });
    driver.pass_window(engine);
}

fn cast_at_and_resolve(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str, at: ObjectId) {
    let object = object_in(engine, Some(PLAYER), ZoneKind::Hand, oracle);
    driver.cast_target(engine, PLAYER, object, Target::Object(at));
    driver.pass_window(engine);
}

fn on_battlefield(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .contains(&object)
}

fn permanent(engine: &MagicEngine, object: ObjectId) -> (bool, i64) {
    match &engine.state.objects().get(object).expect("object").role {
        ObjectRole::Permanent(permanent) => (permanent.tapped, permanent.damage.marked.get()),
        _ => panic!("a permanent"),
    }
}

/// Cast the golem and let it resolve; it can attack from the player's next
/// turn.
fn golem_game(seed: u8) -> (MagicEngine, Driver, ObjectId) {
    let cards = [
        card(BODY, "Creature — Golem", "{0}: Regenerate this creature."),
        card(DESTROY, "Instant", "Destroy target creature."),
        card(
            CINDER,
            "Instant",
            &format!("Generic Node {CINDER} deals 2 damage to target creature."),
        ),
        card(SHIELD, "Instant", "Regenerate target creature."),
    ];
    let mut deck = vec![FILLER; 12];
    deck.extend([BODY, DESTROY, DESTROY, CINDER, SHIELD]);
    let (mut engine, mut driver) = game(seed, &cards, &deck, 5);
    cast_and_resolve(&mut engine, &mut driver, BODY);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    (engine, driver, body)
}

/// Rule 701.19a, 701.19c: a regenerated creature is not destroyed. It
/// becomes tapped, all damage is removed and it leaves combat. The shield
/// protects only once.
#[test]
fn a_regenerated_creature_survives_destruction_tapped_and_without_damage() {
    let (mut engine, mut driver, body) = golem_game(1);
    driver.commit(&mut engine, PLAYER, activate(body));
    driver.pass_window(&mut engine);
    cast_at_and_resolve(&mut engine, &mut driver, CINDER, body);
    assert_eq!(permanent(&engine, body), (false, 2));
    cast_at_and_resolve(&mut engine, &mut driver, DESTROY, body);
    assert!(on_battlefield(&engine, body));
    assert_eq!(permanent(&engine, body), (true, 0));
    // The shield is used up: a second destruction kills the creature.
    cast_at_and_resolve(&mut engine, &mut driver, DESTROY, body);
    assert!(!on_battlefield(&engine, body));
    assert_eq!(zone_count(&engine, PLAYER, ZoneKind::Graveyard), 4);
}

/// Rule 701.19c: a regenerated attacking creature is removed from combat.
#[test]
fn a_regenerated_attacker_leaves_combat() {
    let (mut engine, mut driver, body) = golem_game(2);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    // Declare the attack and act in the declare attackers step.
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![body],
            defender: OPPONENT,
            bands: Vec::new(),
        },
    );
    let attacking = |engine: &MagicEngine| {
        engine
            .active_flow()
            .combat
            .as_ref()
            .is_some_and(|combat| combat.attackers.iter().any(|a| a.attacker == body))
    };
    assert!(attacking(&engine));
    driver.commit(&mut engine, PLAYER, activate(body));
    driver.pass_window(&mut engine);
    cast_at_and_resolve(&mut engine, &mut driver, DESTROY, body);
    assert!(on_battlefield(&engine, body));
    assert!(!attacking(&engine));
}

/// "Regenerate target creature." shields the chosen creature.
#[test]
fn a_regenerate_spell_shields_its_target() {
    let (mut engine, mut driver, body) = golem_game(3);
    cast_at_and_resolve(&mut engine, &mut driver, SHIELD, body);
    cast_at_and_resolve(&mut engine, &mut driver, DESTROY, body);
    assert!(on_battlefield(&engine, body));
    assert_eq!(permanent(&engine, body), (true, 0));
}

/// Rule 701.16a: investigate creates a Clue token under the player's
/// control.
#[test]
fn investigate_creates_a_clue_token() {
    let cards = [card(SPELL, "Sorcery", "Investigate.")];
    let mut deck = vec![FILLER; 10];
    deck.push(SPELL);
    let (mut engine, mut driver) = game(4, &cards, &deck, 1);
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .len();
    cast_and_resolve(&mut engine, &mut driver, SPELL);
    let permanents = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(permanents.len(), battlefield + 1);
    let clue = permanents[permanents.len() - 1];
    assert_eq!(engine.controller(clue), Some(PLAYER));
    let characteristics = engine.current_characteristics(clue).expect("clue");
    // The Clue's one ability draws a card for {2} and a sacrifice.
    assert_eq!(characteristics.abilities.len(), 1);
}

/// Rule 701.34a: proliferate gives each chosen permanent another counter
/// of each kind it has.
#[test]
fn proliferate_adds_a_counter_to_each_chosen_permanent() {
    let cards = [
        card(BODY, "Creature — Golem", ""),
        card(
            COUNTER,
            "Instant",
            "Put a +1/+1 counter on target creature.",
        ),
        card(SPELL, "Sorcery", "Proliferate."),
    ];
    let mut deck = vec![FILLER; 10];
    deck.extend([BODY, COUNTER, SPELL]);
    let (mut engine, mut driver) = game(5, &cards, &deck, 3);
    cast_and_resolve(&mut engine, &mut driver, BODY);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    cast_at_and_resolve(&mut engine, &mut driver, COUNTER, body);
    let power = |engine: &MagicEngine| {
        engine
            .current_characteristics(body)
            .expect("body")
            .power
            .expect("power")
            .get()
    };
    assert_eq!(power(&engine), 3);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let choice = engine
        .pending_proliferate_decision()
        .expect("proliferate decision");
    assert_eq!(choice.candidates, vec![body]);
    driver.next_command = engine.pending_command_id().expect("pending").0;
    driver.checkpoint(&engine);
    let command = choice.choose(vec![body], vec![]).expect("legal choice");
    let outcome = driver.submit(&mut engine, PLAYER, command, String::new());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(power(&engine), 4);
}

/// Rule 701.44a: a creature that explores reveals the top card of its
/// controller's library, and a land card goes to its controller's hand.
#[test]
fn a_creature_that_explores_puts_a_revealed_land_into_hand() {
    let cards = [card(BODY, "Creature — Elf", "{0}: This creature explores.")];
    let mut deck = vec![FILLER; 6];
    deck.extend([FOREST, BODY]);
    let (mut engine, mut driver) = game(6, &cards, &deck, 1);
    cast_and_resolve(&mut engine, &mut driver, BODY);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let (hand, cards_left) = (
        zone_count(&engine, PLAYER, ZoneKind::Hand),
        library(&engine, PLAYER).len(),
    );
    driver.commit(&mut engine, PLAYER, activate(body));
    driver.pass_window(&mut engine);
    assert_eq!(zone_count(&engine, PLAYER, ZoneKind::Hand), hand + 1);
    assert_eq!(library(&engine, PLAYER).len(), cards_left - 1);
    object_in(&engine, Some(PLAYER), ZoneKind::Hand, FOREST);
}

/// Rule 701.36a: populate copies a creature token the player controls.
#[test]
fn populate_copies_a_creature_token() {
    let cards = [
        card(
            SOLDIER,
            "Sorcery",
            "Create a 1/1 white Soldier creature token.",
        ),
        card(SPELL, "Sorcery", "Populate."),
    ];
    let mut deck = vec![FILLER; 10];
    deck.extend([SPELL, SOLDIER]);
    let (mut engine, mut driver) = game(7, &cards, &deck, 2);
    cast_and_resolve(&mut engine, &mut driver, SOLDIER);
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .len();
    assert_eq!(battlefield, 1);
    let outcome = cast_until_decision(&mut engine, &mut driver, SPELL);
    let decision = engine
        .pending_object_choice_decision()
        .unwrap_or_else(|| panic!("populate asks for a token: {outcome:?}"));
    let token = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_eq!(decision.candidates, vec![token]);
    let command = decision.choose(token).expect("legal choice");
    driver.next_command = engine.pending_command_id().expect("pending").0;
    driver.checkpoint(&engine);
    let outcome = driver.submit(&mut engine, PLAYER, command, String::new());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );
}

/// Rule 701.22a: scry looks at the top cards, puts any number on the
/// bottom and the rest on top in any order.
#[test]
fn scry_orders_the_library_as_chosen() {
    let cards = [card(SPELL, "Sorcery", "Scry 2.")];
    let mut deck = vec![FILLER; 8];
    deck.push(SPELL);
    let (mut engine, mut driver) = game(8, &cards, &deck, 1);
    let before = library(&engine, PLAYER);
    let outcome = cast_until_decision(&mut engine, &mut driver, SPELL);
    let MagicOutcome::SuspendedObjectChoice(decision) = &outcome else {
        panic!("scry asks which cards go to the bottom: {outcome:?}");
    };
    let top_card = before[before.len() - 1];
    let second = before[before.len() - 2];
    // The top two cards, top first, and the spell that ends the selection.
    assert_eq!(decision.candidates, vec![top_card, second, decision.source]);
    // Put the top card on the bottom and keep the other on top.
    let outcome = pick(&mut engine, &mut driver, outcome, Some(top_card));
    let outcome = pick(&mut engine, &mut driver, outcome, None);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let after = library(&engine, PLAYER);
    assert_eq!(after.len(), before.len());
    assert_eq!(after.first(), Some(&top_card));
    assert_eq!(after.last(), Some(&second));
    assert_eq!(after[1..after.len() - 1], before[..before.len() - 2]);
}

/// Rule 701.25a: surveil puts any number of the top cards into the
/// graveyard and the rest on top.
#[test]
fn surveil_moves_chosen_cards_to_the_graveyard() {
    let cards = [card(SPELL, "Sorcery", "Surveil 2.")];
    let mut deck = vec![FILLER; 8];
    deck.push(SPELL);
    let (mut engine, mut driver) = game(9, &cards, &deck, 1);
    let before = library(&engine, PLAYER);
    let graveyard = zone_count(&engine, PLAYER, ZoneKind::Graveyard);
    let outcome = cast_until_decision(&mut engine, &mut driver, SPELL);
    let MagicOutcome::SuspendedObjectChoice(decision) = &outcome else {
        panic!("surveil asks which cards go to the graveyard: {outcome:?}");
    };
    let top_card = before[before.len() - 1];
    let second = before[before.len() - 2];
    assert_eq!(decision.candidates, vec![top_card, second, decision.source]);
    let outcome = pick(&mut engine, &mut driver, outcome, Some(top_card));
    let outcome = pick(&mut engine, &mut driver, outcome, None);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let after = library(&engine, PLAYER);
    assert_eq!(after, before[..before.len() - 1]);
    // The spell and the surveilled card.
    assert_eq!(
        zone_count(&engine, PLAYER, ZoneKind::Graveyard),
        graveyard + 2
    );
}
