//! A node-lowered triggered ability: it triggers on its event (rule
//! 603.2), waits until a player would receive priority to go on the stack
//! (rule 603.3), and an effect on its source acts only while the source is
//! the same object (rule 400.7).

use super::test_support::Driver;
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const SOURCE: &str = "Generic Node Trigger";
const DESTROY: &str = "Generic Node Destroy";
const RETURN: &str = "Generic Node Return";

/// A card beside the source: its name, type line and text, who owns it and
/// where it starts.
struct Extra {
    name: &'static str,
    type_line: &'static str,
    text: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
}

fn extra(
    name: &'static str,
    type_line: &'static str,
    text: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
) -> Extra {
    Extra {
        name,
        type_line,
        text,
        owner,
        zone,
    }
}

/// A puzzle with the source creature in `zone` and free instants that
/// destroy or return a creature in the first player's hand. Each player
/// has cards to draw.
fn game(seed: u8, text: &str, zone: ZoneKind) -> MagicEngine {
    game_with(seed, text, zone, false, &[])
}

/// As `game`, with the source tapped or not and more cards in play.
fn game_with(seed: u8, text: &str, zone: ZoneKind, tapped: bool, others: &[Extra]) -> MagicEngine {
    let card = |suffix: &str, name: &str, type_line: &str, text: &str| {
        let mut card = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-0000000{suffix}"), "name": name,
            "layout": "normal", "mana_cost": "{0}", "type_line": type_line,
            "oracle_text": text,
        });
        if type_line.split_whitespace().any(|word| word == "Creature") {
            card["power"] = "2".into();
            card["toughness"] = "2".into();
        }
        card.to_string()
    };
    let mut lines = vec![
        card("0a201", SOURCE, "Creature — Bird", text),
        card("0a202", DESTROY, "Instant", "Destroy target creature."),
        card(
            "0a203",
            RETURN,
            "Instant",
            "Return target creature to its owner's hand.",
        ),
        card("0a204", "Generic Node Filler", "Creature — Bird", ""),
    ];
    for (index, other) in others.iter().enumerate() {
        lines.push(card(
            &format!("0a3{index:02x}"),
            other.name,
            other.type_line,
            other.text,
        ));
    }
    let pack = super::test_support::node_fixture_pack(&lines.join("\n"));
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
        PuzzleCard {
            tapped,
            ..place(id(SOURCE), PLAYER, zone)
        },
        place(id(DESTROY), PLAYER, ZoneKind::Hand),
        place(id(RETURN), PLAYER, ZoneKind::Hand),
    ];
    cards.extend(
        others
            .iter()
            .map(|other| place(id(other.name), other.owner, other.zone)),
    );
    for owner in [PLAYER, OPPONENT] {
        for _ in 0..3 {
            cards.push(place(id("Generic Node Filler"), owner, ZoneKind::Library));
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

fn hand(engine: &MagicEngine, player: PlayerId) -> usize {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .len()
}

fn life(engine: &MagicEngine, player: PlayerId) -> i64 {
    engine.player(player).expect("player").life.get()
}

fn power(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .current_characteristics(object)
        .expect("characteristics")
        .power
        .expect("creature power")
        .get()
}

/// Cast a free spell from the first player's hand and let it resolve.
fn cast(engine: &mut MagicEngine, driver: &mut Driver, name: &str, target: Option<ObjectId>) {
    let object = named(engine, ZoneKind::Hand, Some(PLAYER), name);
    match target {
        Some(target) => driver.cast_target(engine, PLAYER, object, Target::Object(target)),
        None => driver.commit(engine, PLAYER, MagicCommand::CastSpell { object }),
    }
    for _ in 0..2 {
        driver.pass_holder(engine);
    }
}

/// The creature enters, its trigger goes on the stack once, and its
/// controller draws as it resolves (rule 603.6a).
#[test]
fn an_enters_trigger_resolves_once() {
    let mut engine = game(1, "When this creature enters, draw a card.", ZoneKind::Hand);
    let mut driver = Driver::new();
    let before = hand(&engine, PLAYER);
    cast(&mut engine, &mut driver, SOURCE, None);
    assert_eq!(engine.stack_objects().len(), 1, "one enters trigger");
    driver.resolve(&mut engine);
    assert_eq!(hand(&engine, PLAYER), before);
    assert!(engine.stack_objects().is_empty());
}

/// A creature put into a graveyard from the battlefield dies (rule 700.4),
/// and its leaves-the-battlefield trigger looks back (rule 603.10a).
#[test]
fn a_dies_trigger_resolves_after_the_source_left() {
    let mut engine = game(
        2,
        "When this creature dies, you gain 2 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast(&mut engine, &mut driver, DESTROY, Some(source));
    assert_eq!(engine.stack_objects().len(), 1, "one dies trigger");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 22);
    // A creature that leaves for another zone does not die.
    let mut engine = game(
        3,
        "When this creature dies, you gain 2 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast(&mut engine, &mut driver, RETURN, Some(source));
    assert!(engine.stack_objects().is_empty());
    assert_eq!(life(&engine, PLAYER), 20);
}

/// The trigger reads its source as the live object. Returned to hand in
/// response, the source is a new object and the pump does nothing.
#[test]
fn an_effect_on_the_source_needs_the_same_object() {
    let text = "When this creature enters, it gets +1/+1 until end of turn.";
    let mut engine = game(4, text, ZoneKind::Hand);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    driver.resolve(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    assert_eq!(power(&engine, source), 3);

    let mut engine = game(5, text, ZoneKind::Hand);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    assert_eq!(engine.stack_objects().len(), 1, "enters trigger");
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast(&mut engine, &mut driver, RETURN, Some(source));
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
}

/// Declared as an attacker, the creature's trigger pumps it.
#[test]
fn an_attack_trigger_pumps_the_attacker() {
    let mut engine = game(
        6,
        "Whenever this creature attacks, it gets +1/+0 until end of turn.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    // Declaring the attack passes priority, which resolves the trigger.
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    assert_eq!(power(&engine, source), 3);
}

/// "Your upkeep" triggers on its controller's upkeep, not the opponent's.
#[test]
fn an_upkeep_trigger_waits_for_its_controllers_turn() {
    let mut engine = game(
        7,
        "At the beginning of your upkeep, you lose 1 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(life(&engine, PLAYER), 20);
    driver.finish_turn(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 19);
    assert_eq!(life(&engine, OPPONENT), 20);
}

const LAND: &str = "Generic Node Land";
const OPPOSING_LAND: &str = "Generic Node Opposing Land";
const OPPOSING_CREATURE: &str = "Generic Node Opposing Creature";
const BLOCKER: &str = "Generic Node Blocker";
const UNTAP: &str = "Generic Node Untap";
const SPARK: &str = "Generic Node Spark";

/// Resolve every object on the stack.
fn resolve_all(engine: &mut MagicEngine, driver: &mut Driver) {
    while !engine.stack_objects().is_empty() {
        driver.resolve(engine);
    }
}

fn play_land(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, name: &str) {
    let land = named(engine, ZoneKind::Hand, Some(player), name);
    driver.commit(engine, player, MagicCommand::PlayLand { object: land });
}

fn cast_free(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, name: &str) {
    let object = named(engine, ZoneKind::Hand, Some(player), name);
    driver.commit(engine, player, MagicCommand::CastSpell { object });
}

fn cast_at(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    name: &str,
    target: ObjectId,
) {
    let object = named(engine, ZoneKind::Hand, Some(player), name);
    driver.cast_target(engine, player, object, Target::Object(target));
}

/// The opponent's precombat main phase, after the first player's turn.
fn opponents_main(engine: &mut MagicEngine, driver: &mut Driver) {
    driver.finish_turn(engine);
    driver.enter_main(engine);
    assert_eq!(engine.active_player(), Some(OPPONENT));
}

/// Landfall waits for a land its controller's permanent enters under that
/// player's control (rule 603.6a). An opponent's land does nothing.
#[test]
fn a_landfall_trigger_waits_for_its_controllers_land() {
    let others = [
        extra(LAND, "Basic Land — Forest", "", PLAYER, ZoneKind::Hand),
        extra(
            OPPOSING_LAND,
            "Basic Land — Forest",
            "",
            OPPONENT,
            ZoneKind::Hand,
        ),
    ];
    let mut engine = game_with(
        8,
        "Whenever a land you control enters, you gain 1 life.",
        ZoneKind::Battlefield,
        false,
        &others,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, PLAYER, LAND);
    assert_eq!(engine.stack_objects().len(), 1, "landfall trigger");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
    opponents_main(&mut engine, &mut driver);
    play_land(&mut engine, &mut driver, OPPONENT, OPPOSING_LAND);
    assert!(engine.stack_objects().is_empty(), "an opponent's land");
    assert_eq!(life(&engine, PLAYER), 21);
}

/// "Another creature you control" excludes the source, the opponent's
/// creatures and the player's other permanents.
#[test]
fn another_creatures_entry_triggers_for_its_controller_only() {
    let others = [
        extra(
            "Generic Node Mate",
            "Creature — Bird",
            "",
            PLAYER,
            ZoneKind::Hand,
        ),
        extra(
            OPPOSING_CREATURE,
            "Creature — Bird",
            "",
            OPPONENT,
            ZoneKind::Hand,
        ),
        extra(LAND, "Basic Land — Forest", "", PLAYER, ZoneKind::Hand),
    ];
    let text = "Whenever another creature you control enters, you gain 1 life.";
    let mut engine = game_with(9, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, PLAYER, LAND);
    assert!(engine.stack_objects().is_empty(), "a land is no creature");
    cast_free(&mut engine, &mut driver, PLAYER, "Generic Node Mate");
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    assert_eq!(engine.stack_objects().len(), 1, "the other creature enters");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
    opponents_main(&mut engine, &mut driver);
    cast_free(&mut engine, &mut driver, OPPONENT, OPPOSING_CREATURE);
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    assert!(engine.stack_objects().is_empty(), "an opponent's creature");
    // The source itself is not another creature.
    let mut engine = game(10, text, ZoneKind::Hand);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    assert!(engine.stack_objects().is_empty(), "the source entering");
    assert_eq!(life(&engine, PLAYER), 20);
}

/// A creature the controller controls dies as it is put into a graveyard
/// from the battlefield (rule 700.4). An opponent's creature does not
/// trigger it, and neither does a creature that leaves for another zone.
#[test]
fn another_creatures_death_triggers_for_its_controller_only() {
    let others = [
        extra(
            "Generic Node Mate",
            "Creature — Bird",
            "",
            PLAYER,
            ZoneKind::Battlefield,
        ),
        extra(
            OPPOSING_CREATURE,
            "Creature — Bird",
            "",
            OPPONENT,
            ZoneKind::Battlefield,
        ),
    ];
    let text = "Whenever another creature you control dies, you gain 1 life.";
    let mut engine = game_with(11, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let opposing = named(&engine, ZoneKind::Battlefield, None, OPPOSING_CREATURE);
    cast(&mut engine, &mut driver, DESTROY, Some(opposing));
    assert!(engine.stack_objects().is_empty(), "an opponent's creature");
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast(&mut engine, &mut driver, RETURN, Some(mate));
    assert!(engine.stack_objects().is_empty(), "returned, not dead");
    assert_eq!(life(&engine, PLAYER), 20);
    let mut engine = game_with(12, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast(&mut engine, &mut driver, DESTROY, Some(mate));
    assert_eq!(engine.stack_objects().len(), 1, "the other creature dies");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);
    // The source dying is not another creature dying.
    let mut engine = game_with(13, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast(&mut engine, &mut driver, DESTROY, Some(source));
    assert!(engine.stack_objects().is_empty(), "the source itself");
}

/// After another creature dies, the source is the same object it was, so
/// an effect on "this creature" applies to it (rule 400.7 concerns only an
/// object that changed zones).
#[test]
fn another_creature_dying_puts_a_counter_on_the_source() {
    let others = [extra(
        "Generic Node Mate",
        "Creature — Bird",
        "",
        PLAYER,
        ZoneKind::Battlefield,
    )];
    let text = "Whenever another creature you control dies, put a +1/+1 counter on this creature.";
    let mut engine = game_with(14, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast(&mut engine, &mut driver, DESTROY, Some(mate));
    assert_eq!(engine.stack_objects().len(), 1, "the other creature dies");
    driver.resolve(&mut engine);
    assert_eq!(power(&engine, source), 3);
}

/// "Whenever you cast a noncreature spell" waits for its controller's
/// casting of a spell that is not a creature (rule 601.2i).
#[test]
fn a_noncreature_cast_trigger_ignores_creature_spells() {
    let others = [extra(
        "Generic Node Mate",
        "Creature — Bird",
        "",
        PLAYER,
        ZoneKind::Hand,
    )];
    let text = "Whenever you cast a noncreature spell, you gain 1 life.";
    let mut engine = game_with(14, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    cast_free(&mut engine, &mut driver, PLAYER, "Generic Node Mate");
    assert_eq!(engine.stack_objects().len(), 1, "only the creature spell");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 20);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast_at(&mut engine, &mut driver, PLAYER, RETURN, source);
    assert_eq!(engine.stack_objects().len(), 2, "the spell and its trigger");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
}

/// A trigger on the opponent's spells ignores the controller's own.
#[test]
fn an_opponents_cast_trigger_ignores_the_controllers_spells() {
    let others = [extra(
        SPARK,
        "Instant",
        "Draw a card.",
        OPPONENT,
        ZoneKind::Hand,
    )];
    let text = "Whenever an opponent casts a spell, you gain 1 life.";
    let mut engine = game_with(15, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast_at(&mut engine, &mut driver, PLAYER, RETURN, source);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "the controller's own spell"
    );
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 20);
    let mut engine = game_with(16, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    opponents_main(&mut engine, &mut driver);
    cast_free(&mut engine, &mut driver, OPPONENT, SPARK);
    assert_eq!(engine.stack_objects().len(), 2, "the spell and its trigger");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
}

/// "Triggers only once each turn" counts per turn: the second spell of the
/// turn does not trigger it (rule 603.2).
#[test]
fn a_once_each_turn_cast_trigger_fires_once() {
    let others = [extra(
        "Generic Node Mate",
        "Creature — Bird",
        "",
        PLAYER,
        ZoneKind::Battlefield,
    )];
    let text = "Whenever you cast a noncreature spell, you gain 1 life. This ability triggers only once each turn.";
    let mut engine = game_with(17, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast_at(&mut engine, &mut driver, PLAYER, RETURN, mate);
    assert_eq!(engine.stack_objects().len(), 2, "the spell and its trigger");
    cast_at(&mut engine, &mut driver, PLAYER, DESTROY, mate);
    assert_eq!(engine.stack_objects().len(), 3, "no second trigger");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
}

/// "Your second spell each turn" waits for the second cast of the turn.
#[test]
fn an_ordinal_cast_trigger_waits_for_the_second_spell() {
    let others = [extra(
        "Generic Node Mate",
        "Creature — Bird",
        "",
        PLAYER,
        ZoneKind::Battlefield,
    )];
    let text = "Whenever you cast your second spell each turn, you gain 1 life.";
    let mut engine = game_with(18, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast_at(&mut engine, &mut driver, PLAYER, RETURN, mate);
    assert_eq!(engine.stack_objects().len(), 1, "the first spell");
    cast_at(&mut engine, &mut driver, PLAYER, DESTROY, mate);
    assert_eq!(engine.stack_objects().len(), 3, "the second spell triggers");
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21);
}

/// The creature deals combat damage to the opponent (rule 510.2). Blocked,
/// it deals damage to the blocker and the trigger waits.
#[test]
fn a_combat_damage_trigger_needs_damage_to_a_player() {
    let text = "Whenever this creature deals combat damage to a player, you gain 1 life.";
    let mut engine = game(19, text, ZoneKind::Battlefield);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(life(&engine, OPPONENT), 18);
    assert_eq!(engine.stack_objects().len(), 1, "combat damage trigger");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);

    let others = [extra(
        BLOCKER,
        "Creature — Bird",
        "",
        OPPONENT,
        ZoneKind::Battlefield,
    )];
    let mut engine = game_with(20, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    let blocker = named(&engine, ZoneKind::Battlefield, None, BLOCKER);
    driver.commit(
        &mut engine,
        OPPONENT,
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: source,
            }],
        },
    );
    driver.pass_window(&mut engine);
    assert_eq!(life(&engine, OPPONENT), 20);
    assert!(engine.stack_objects().is_empty(), "blocked");
    assert_eq!(life(&engine, PLAYER), 20);
}

/// "Each upkeep" waits for every player's upkeep, and "each opponent's
/// upkeep" for the opponents' alone.
#[test]
fn upkeep_triggers_follow_the_turn_player() {
    let mut engine = game(
        21,
        "At the beginning of each upkeep, you lose 1 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 19, "the opponent's upkeep");
    driver.finish_turn(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 18, "the controller's own upkeep");

    let mut engine = game(
        22,
        "At the beginning of each opponent's upkeep, you lose 1 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 19, "the opponent's upkeep");
    driver.finish_turn(&mut engine);
    assert!(engine.stack_objects().is_empty(), "the controller's upkeep");
    assert_eq!(life(&engine, PLAYER), 19);
}

/// An ability that waits for either of two events triggers on each.
#[test]
fn an_enters_or_attacks_trigger_fires_on_both_events() {
    let text = "Whenever this creature enters or attacks, you gain 1 life.";
    let mut engine = game(23, text, ZoneKind::Hand);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    assert_eq!(engine.stack_objects().len(), 1, "the entry");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);
    let mut engine = game(24, text, ZoneKind::Battlefield);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    // The puzzle's setup enters the creature, which triggers the entry.
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 21, "the entry");
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    assert_eq!(life(&engine, PLAYER), 22, "the attack");
}

/// The tap condition of an intervening "if" holds as the event happens and
/// as the ability resolves (rule 603.4): untapped in response, it does
/// nothing.
#[test]
fn an_intervening_if_is_checked_again_on_resolution() {
    let text =
        "At the beginning of each opponent's upkeep, if this creature is tapped, you gain 1 life.";
    let others = [extra(
        UNTAP,
        "Instant",
        "Untap target creature.",
        PLAYER,
        ZoneKind::Hand,
    )];
    let mut engine = game_with(25, text, ZoneKind::Battlefield, true, &others);
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(engine.stack_objects().len(), 1, "tapped at the upkeep");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);

    let mut engine = game_with(26, text, ZoneKind::Battlefield, true, &others);
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(engine.stack_objects().len(), 1, "tapped at the upkeep");
    // The turn's player holds priority first.
    driver.pass_holder(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast_at(&mut engine, &mut driver, PLAYER, UNTAP, source);
    resolve_all(&mut engine, &mut driver);
    assert_eq!(life(&engine, PLAYER), 20, "untapped before it resolved");

    // Untapped as the event happens, the trigger is never put on the stack.
    let mut engine = game_with(27, text, ZoneKind::Battlefield, false, &others);
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert!(engine.stack_objects().is_empty(), "untapped at the upkeep");
}

/// "If a creature died this turn" is false until a creature dies.
#[test]
fn an_intervening_history_condition_is_checked_as_the_event_happens() {
    let others = [extra(
        "Generic Node Mate",
        "Creature — Bird",
        "",
        PLAYER,
        ZoneKind::Hand,
    )];
    let text = "When this creature enters, if a creature died this turn, you gain 1 life.";
    let mut engine = game_with(28, text, ZoneKind::Hand, false, &others);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    assert!(engine.stack_objects().is_empty(), "no creature died");
    assert_eq!(life(&engine, PLAYER), 20);
    let mut engine = game_with(29, text, ZoneKind::Hand, false, &others);
    let mut driver = Driver::new();
    cast_free(&mut engine, &mut driver, PLAYER, "Generic Node Mate");
    resolve_all(&mut engine, &mut driver);
    let mate = named(&engine, ZoneKind::Battlefield, None, "Generic Node Mate");
    cast(&mut engine, &mut driver, DESTROY, Some(mate));
    cast(&mut engine, &mut driver, SOURCE, None);
    assert_eq!(engine.stack_objects().len(), 1, "a creature died");
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);
}

/// A trigger on permanents we control is restricted by control even
/// though each permanent goes to its owner's graveyard (rule 400.3).
#[test]
fn all_graveyard_owners_do_not_remove_the_controller_restriction() {
    use super::test_support::assert_recipient_roots;
    let text = "Whenever an artifact you control is put into a graveyard from the battlefield, you gain 1 life.";
    for owner in [PLAYER, OPPONENT] {
        let others = [extra(
            "Test Relic",
            "Artifact Creature — Bird",
            "",
            owner,
            ZoneKind::Battlefield,
        )];
        let mut engine = game_with(77, text, ZoneKind::Battlefield, false, &others);
        let mut driver = Driver::new();
        let mate = named(&engine, ZoneKind::Battlefield, None, "Test Relic");
        cast(&mut engine, &mut driver, DESTROY, Some(mate));
        assert_eq!(engine.stack_objects().len(), usize::from(owner == PLAYER));
        assert_recipient_roots(&engine);
        resolve_all(&mut engine, &mut driver);
        assert_eq!(life(&engine, PLAYER), if owner == PLAYER { 21 } else { 20 });
        assert_recipient_roots(&engine);
    }
}

/// Rule 603.4 uses the current battlefield at both observations. The
/// trigger can outlive its source and still use its original controller.
#[test]
fn an_intervening_count_uses_the_battlefield_at_both_checks() {
    use super::test_support::assert_recipient_roots;
    const MATE: &str = "Generic Artifact";
    let text = "When this creature enters, if you control an artifact, draw a card.";
    for (seed, owner, destroyed, draws) in [
        (71, OPPONENT, None, false),
        (72, PLAYER, None, true),
        (73, PLAYER, Some(MATE), false),
        (74, PLAYER, Some(SOURCE), true),
    ] {
        let others = [extra(
            MATE,
            "Artifact Creature — Bird",
            "",
            owner,
            ZoneKind::Battlefield,
        )];
        let mut engine = game_with(seed, text, ZoneKind::Hand, false, &others);
        let mut driver = Driver::new();
        cast(&mut engine, &mut driver, SOURCE, None);
        assert_eq!(engine.stack_objects().len(), usize::from(owner == PLAYER));
        assert_recipient_roots(&engine);
        if let Some(name) = destroyed {
            let permanent = named(&engine, ZoneKind::Battlefield, None, name);
            cast(&mut engine, &mut driver, DESTROY, Some(permanent));
            assert_eq!(engine.stack_objects().len(), 1);
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
        let before = hand(&engine, PLAYER);
        resolve_all(&mut engine, &mut driver);
        assert_eq!(
            hand(&engine, PLAYER),
            before + usize::from(draws),
            "seed {seed}"
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn controller_events_trigger_once_for_a_gain_and_once_per_draw() {
    use super::test_support::assert_recipient_roots;

    for (seed, ability, action) in [
        (
            40,
            "Whenever you gain life, put a +1/+1 counter on this creature.",
            "You gain 3 life.",
        ),
        (
            41,
            "Whenever you draw a card, put a +1/+1 counter on this creature.",
            "Draw a card.",
        ),
    ] {
        let others = [
            extra("Friendly Probe", "Instant", action, PLAYER, ZoneKind::Hand),
            extra("Other Probe", "Instant", action, OPPONENT, ZoneKind::Hand),
        ];
        let mut engine = game_with(seed, ability, ZoneKind::Battlefield, false, &others);
        let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        cast(&mut engine, &mut driver, "Friendly Probe", None);
        assert_eq!(engine.stack_objects().len(), 1);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(power(&engine, source), 3);
        opponents_main(&mut engine, &mut driver);
        cast_free(&mut engine, &mut driver, OPPONENT, "Other Probe");
        driver.resolve(&mut engine);
        assert!(engine.stack_objects().is_empty());
        assert_eq!(power(&engine, source), 3);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn damage_to_the_source_triggers_even_when_lethal() {
    use super::test_support::assert_recipient_roots;
    let text = "Whenever this creature is dealt damage, you gain 1 life.";
    let ping = "Generic Damage Spell";
    for target in [SOURCE, BLOCKER] {
        let others = [
            extra(
                BLOCKER,
                "Creature — Bird",
                "",
                OPPONENT,
                ZoneKind::Battlefield,
            ),
            extra(
                ping,
                "Instant",
                "Generic Damage Spell deals 2 damage to target creature.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ];
        let mut engine = game_with(94, text, ZoneKind::Battlefield, false, &others);
        let mut driver = Driver::new();
        let victim = named(&engine, ZoneKind::Battlefield, None, target);
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), ping);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Object(victim));
        // The trigger replaces the spell on the stack before priority returns.
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_recipient_roots(&engine);
        if target == SOURCE {
            assert_eq!(engine.stack_objects().len(), 1);
            named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE);
            driver.checkpoint(&engine);
            driver.resolve(&mut engine);
            assert_eq!(life(&engine, PLAYER), 21);
        } else {
            assert!(engine.stack_objects().is_empty());
            assert_eq!(life(&engine, PLAYER), 20);
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_player_attacks_once_per_nonempty_declaration() {
    use super::test_support::assert_recipient_roots;
    let others = ["First Bird", "Second Bird"]
        .map(|name| extra(name, "Creature — Bird", "", PLAYER, ZoneKind::Battlefield));
    for attack in [false, true] {
        let mut engine = game_with(
            95,
            "Whenever you attack, you gain 1 life.",
            ZoneKind::Battlefield,
            false,
            &others,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        driver.enter_attack_declaration(&mut engine);
        let attackers = if attack {
            others
                .iter()
                .map(|other| named(&engine, ZoneKind::Battlefield, None, other.name))
                .collect()
        } else {
            Vec::new()
        };
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers,
                defender: OPPONENT,
                bands: Vec::new(),
            },
        );
        assert_eq!(engine.stack_objects().len(), usize::from(attack));
        assert_recipient_roots(&engine);
        if attack {
            driver.resolve(&mut engine);
            assert_eq!(life(&engine, PLAYER), 21);
            assert_recipient_roots(&engine);
        }
    }
}

#[test]
fn that_player_at_upkeep_loses_life_and_draws_the_cards() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game(
        96,
        "At the beginning of each player's upkeep, that player loses 2 life and draws two cards.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(engine.stack_objects().len(), 1);
    let before = hand(&engine, OPPONENT);
    let own = hand(&engine, PLAYER);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, OPPONENT), 18);
    assert_eq!(hand(&engine, OPPONENT), before + 2);
    assert_eq!(life(&engine, PLAYER), 20);
    assert_eq!(hand(&engine, PLAYER), own);
    assert_recipient_roots(&engine);
}

#[test]
fn that_player_is_the_player_dealt_combat_damage() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game(
        97,
        "Whenever this creature deals combat damage to a player, that player loses 1 life.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(life(&engine, OPPONENT), 18);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, OPPONENT), 17);
    assert_eq!(life(&engine, PLAYER), 20);
    assert_recipient_roots(&engine);
}

#[test]
fn only_the_named_players_second_draw_triggers_in_a_batch() {
    use super::test_support::assert_recipient_roots;
    for (text, own) in [
        (
            "Whenever you draw your second card each turn, you gain 1 life.",
            true,
        ),
        (
            "Whenever an opponent draws their second card each turn, you gain 1 life.",
            false,
        ),
    ] {
        let others = [
            extra(
                "Friendly Probe",
                "Instant",
                "Draw two cards.",
                PLAYER,
                ZoneKind::Hand,
            ),
            extra(
                "Other Probe",
                "Instant",
                "Draw two cards.",
                OPPONENT,
                ZoneKind::Hand,
            ),
        ];
        let mut engine = game_with(98, text, ZoneKind::Battlefield, false, &others);
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        cast(&mut engine, &mut driver, "Friendly Probe", None);
        assert_eq!(engine.stack_objects().len(), usize::from(own));
        assert_recipient_roots(&engine);
        resolve_all(&mut engine, &mut driver);
        opponents_main(&mut engine, &mut driver);
        cast_free(&mut engine, &mut driver, OPPONENT, "Other Probe");
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_eq!(engine.stack_objects().len(), usize::from(!own));
        assert_recipient_roots(&engine);
        resolve_all(&mut engine, &mut driver);
        assert_eq!(life(&engine, PLAYER), 21);
        assert_eq!(life(&engine, OPPONENT), 20);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn the_damaged_player_chooses_two_cards_from_their_own_hand() {
    use super::test_support::assert_recipient_roots;
    let others = ["First Card", "Second Card", "Third Card"]
        .map(|name| extra(name, "Creature — Bird", "", OPPONENT, ZoneKind::Hand));
    let mut engine = game_with(
        99,
        "Whenever this creature deals combat damage to a player, that player discards two cards.",
        ZoneKind::Battlefield,
        false,
        &others,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    assert_recipient_roots(&engine);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    // The instruction cursor asks for the discarded cards one at a time.
    for remaining in [3, 2] {
        let discard = engine
            .pending_object_choice_decision()
            .unwrap_or_else(|| panic!("damaged player's choice ({remaining}): {outcome:?}"));
        driver.next_command = engine.pending_command_id().expect("discard command").0;
        assert_eq!((discard.player, discard.authority), (OPPONENT, OPPONENT));
        assert_eq!(discard.candidates.len(), remaining);
        let public = engine.semantic_reference_graph(PLAYER).unwrap();
        assert!(
            public
                .pending_object_choice
                .is_none_or(|choice| choice.candidates.is_empty())
        );
        assert_recipient_roots(&engine);
        let choice = discard.choose(discard.candidates[1]).unwrap();
        if remaining == 3 {
            let next = driver.submit(&mut engine, OPPONENT, choice, "first discard".to_owned());
            assert!(
                matches!(next, MagicOutcome::SuspendedObjectChoice(_)),
                "second discard choice: {next:?}"
            );
        } else {
            driver.commit(&mut engine, OPPONENT, choice);
        }
    }
    assert_eq!(hand(&engine, OPPONENT), 1);
    assert_eq!(hand(&engine, PLAYER), 2);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(OPPONENT)))
            .len(),
        2
    );
    assert_recipient_roots(&engine);
}

#[test]
fn damage_to_each_player_only_triggers_once_for_an_opponent() {
    use super::test_support::assert_recipient_roots;
    let text = "{T}: This creature deals 1 damage to each player.\nWhenever this creature deals damage to an opponent, you gain 2 life.";
    let mut engine = game(100, text, ZoneKind::Battlefield);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    assert_eq!(life(&engine, PLAYER), 19);
    assert_eq!(life(&engine, OPPONENT), 19);
    assert_eq!(engine.stack_objects().len(), 1);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 21);
    assert_eq!(life(&engine, OPPONENT), 19);
    assert_recipient_roots(&engine);
}

#[test]
fn entry_counters_register_their_keyword_in_a_minimal_catalog() {
    let mut engine = game(
        101,
        "This creature enters with a flying counter on it.",
        ZoneKind::Hand,
    );
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let flying = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(
        engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    super::test_support::assert_recipient_roots(&engine);
}

#[test]
fn the_damaged_player_discards_their_entire_hand() {
    let others = ["First Card", "Second Card", "Third Card"]
        .map(|name| extra(name, "Creature — Bird", "", OPPONENT, ZoneKind::Hand));
    let mut engine = game_with(
        102,
        "Whenever this creature deals damage to an opponent, that player discards their hand.",
        ZoneKind::Battlefield,
        false,
        &others,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    super::test_support::assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(hand(&engine, OPPONENT), 0);
    assert_eq!(hand(&engine, PLAYER), 2);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(OPPONENT)))
            .len(),
        3
    );
    super::test_support::assert_recipient_roots(&engine);
}

#[test]
fn connive_draws_and_discards_even_after_the_source_leaves() {
    use super::test_support::assert_recipient_roots;
    for returned in [false, true] {
        let mut engine = game(
            103,
            "When this creature enters, it connives.",
            ZoneKind::Hand,
        );
        let mut driver = Driver::new();
        cast(&mut engine, &mut driver, SOURCE, None);
        let original = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        if returned {
            cast(&mut engine, &mut driver, RETURN, Some(original));
        }
        let before = hand(&engine, PLAYER);
        assert_recipient_roots(&engine);
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let choice = engine
            .pending_object_choice_decision()
            .unwrap_or_else(|| panic!("expected connive discard, got {outcome:?}"));
        assert_eq!(choice.player, PLAYER);
        assert_eq!(hand(&engine, PLAYER), before + 1);
        let drawn = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Node Filler");
        assert_recipient_roots(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(&mut engine, PLAYER, choice.choose(drawn).unwrap());
        assert_eq!(hand(&engine, PLAYER), before);
        if returned {
            let card = named(&engine, ZoneKind::Hand, Some(PLAYER), SOURCE);
            assert_ne!(original, card);
            assert!(
                engine
                    .state
                    .objects()
                    .get(card)
                    .unwrap()
                    .counters
                    .is_empty()
            );
        } else {
            assert_eq!(power(&engine, original), 3);
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn adapt_and_monstrosity_affect_only_the_original_creature_once() {
    use super::test_support::assert_recipient_roots;
    for (text, amount) in [("{0}: Adapt 2.", 2), ("{0}: Monstrosity 3.", 3)] {
        for returned in [false, true] {
            let mut engine = game(104, text, ZoneKind::Battlefield);
            let mut driver = Driver::new();
            driver.enter_main(&mut engine);
            let original = named(&engine, ZoneKind::Battlefield, None, SOURCE);
            let activate = MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: original,
                    ability_ordinal: 0,
                },
            };
            driver.commit(&mut engine, PLAYER, activate.clone());
            assert_recipient_roots(&engine);
            if returned {
                cast(&mut engine, &mut driver, RETURN, Some(original));
            }
            driver.resolve(&mut engine);
            assert_recipient_roots(&engine);
            if returned {
                cast(&mut engine, &mut driver, SOURCE, None);
                let fresh = named(&engine, ZoneKind::Battlefield, None, SOURCE);
                assert_ne!(fresh, original);
                assert_eq!(power(&engine, fresh), 2);
            } else {
                assert_eq!(power(&engine, original), 2 + amount);
                driver.commit(&mut engine, PLAYER, activate);
                driver.resolve(&mut engine);
                assert_eq!(power(&engine, original), 2 + amount);
            }
            assert_recipient_roots(&engine);
        }
    }
}

#[test]
fn an_upkeep_discard_pays_for_keeping_the_creature() {
    use super::test_support::assert_recipient_roots;
    for paid in [true, false] {
        let mut engine = game(
            105,
            "At the beginning of your upkeep, sacrifice this creature unless you discard a card.",
            ZoneKind::Battlefield,
        );
        let mut driver = Driver::new();
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        let original = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        let before = hand(&engine, PLAYER);
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let decision = engine
            .pending_object_choice_decision()
            .unwrap_or_else(|| panic!("expected optional discard, got {outcome:?}"));
        assert_eq!(decision.player, PLAYER);
        assert_eq!(decision.candidates.len(), before);
        assert_recipient_roots(&engine);
        let command = if paid {
            decision.choose(decision.candidates[0]).unwrap()
        } else {
            MagicCommand::DecisionCancellation {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
            }
        };
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(&mut engine, PLAYER, command);
        assert_eq!(hand(&engine, PLAYER), before - usize::from(paid));
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&original),
            paid
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
                .len(),
            1
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn entry_sacrifice_uses_the_controller_or_each_opponent() {
    use super::test_support::assert_recipient_roots;
    for (text, chooser, companion) in [
        (
            "When this creature enters, sacrifice a creature.",
            PLAYER,
            "Ally",
        ),
        (
            "When this creature enters, each opponent sacrifices a creature of their choice.",
            OPPONENT,
            "Rival",
        ),
    ] {
        let mut engine = game_with(
            106,
            text,
            ZoneKind::Hand,
            false,
            &[
                extra("Ally", "Creature — Bird", "", PLAYER, ZoneKind::Battlefield),
                extra(
                    "Rival",
                    "Creature — Bird",
                    "",
                    OPPONENT,
                    ZoneKind::Battlefield,
                ),
                extra(
                    "Other",
                    "Creature — Bird",
                    "",
                    OPPONENT,
                    ZoneKind::Battlefield,
                ),
            ],
        );
        let mut driver = Driver::new();
        cast(&mut engine, &mut driver, SOURCE, None);
        assert_eq!(engine.stack_objects().len(), 1);
        let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        let selected = named(&engine, ZoneKind::Battlefield, None, companion);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let command = if chooser == PLAYER {
            let choice = engine
                .pending_object_choice_decision()
                .expect("one permanent");
            assert_eq!((choice.player, choice.authority), (PLAYER, PLAYER));
            assert_eq!(choice.candidates.len(), 2);
            assert!(choice.candidates.contains(&source));
            choice.choose(selected).unwrap()
        } else {
            let choice = engine
                .pending_object_group_decision()
                .expect("opponent sacrifice");
            assert_eq!((choice.player, choice.authority), (OPPONENT, OPPONENT));
            assert_eq!((choice.minimum, choice.maximum), (1, 1));
            assert_eq!(choice.candidates.len(), 2);
            assert!(!choice.candidates.contains(&source));
            choice.choose(vec![selected]).unwrap()
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(&mut engine, chooser, command);
        assert_eq!(named(&engine, ZoneKind::Battlefield, None, SOURCE), source);
        named(&engine, ZoneKind::Graveyard, Some(chooser), companion);
        assert!(engine.stack_objects().is_empty());
        assert_recipient_roots(&engine);
    }
}

#[test]
fn entry_sacrifice_skips_an_opponent_with_no_candidates() {
    let mut engine = game(
        107,
        "When this creature enters, each opponent sacrifices a creature of their choice.",
        ZoneKind::Hand,
    );
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver, SOURCE, None);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert!(engine.pending_object_group_decision().is_none());
    super::test_support::assert_recipient_roots(&engine);
}

#[test]
fn a_death_observer_triggers_on_itself_but_cannot_modify_the_new_object() {
    use super::test_support::assert_recipient_roots;
    let text = "Whenever a creature dies, put a +1/+1 counter on this creature.";
    let mut engine = game_with(
        108,
        text,
        ZoneKind::Battlefield,
        false,
        &[
            extra(
                "Visitor",
                "Creature — Bird",
                "",
                OPPONENT,
                ZoneKind::Battlefield,
            ),
            extra(
                "Second Destroy",
                "Instant",
                "Destroy target creature.",
                PLAYER,
                ZoneKind::Hand,
            ),
        ],
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let other = named(&engine, ZoneKind::Battlefield, None, "Visitor");
    cast(&mut engine, &mut driver, DESTROY, Some(other));
    assert_eq!(engine.stack_objects().len(), 1);
    driver.resolve(&mut engine);
    assert_eq!(power(&engine, source), 3);
    driver.checkpoint(&engine);
    cast(&mut engine, &mut driver, "Second Destroy", Some(source));
    assert_eq!(engine.stack_objects().len(), 1);
    assert_recipient_roots(&engine);
    let successor = named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE);
    assert_ne!(source, successor);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE),
        successor
    );
    assert_recipient_roots(&engine);
}

#[test]
fn a_dies_trigger_uses_the_departing_creatures_last_power() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game_with(
        109,
        "When this creature dies, you gain life equal to its power.",
        ZoneKind::Battlefield,
        false,
        &[extra(
            "Boost",
            "Instant",
            "Target creature gets +2/+0 until end of turn.",
            PLAYER,
            ZoneKind::Hand,
        )],
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    cast(&mut engine, &mut driver, "Boost", Some(source));
    assert_eq!(power(&engine, source), 4);
    cast(&mut engine, &mut driver, DESTROY, Some(source));
    assert_eq!(engine.stack_objects().len(), 1);
    assert_eq!(life(&engine, PLAYER), 20);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 24);
    assert_recipient_roots(&engine);
}

#[test]
fn an_observer_reads_its_own_last_power_instead_of_the_departing_artifacts_power() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game_with(
        110,
        "Whenever an artifact you control is put into a graveyard from the battlefield, you gain life equal to this creature's power.",
        ZoneKind::Battlefield,
        false,
        &[
            extra(
                "Boost",
                "Instant",
                "Target creature gets +2/+0 until end of turn.",
                PLAYER,
                ZoneKind::Hand,
            ),
            extra(
                "Worker",
                "Artifact Creature — Construct",
                "",
                PLAYER,
                ZoneKind::Battlefield,
            ),
        ],
    );
    let mut driver = Driver::new();
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let worker = named(&engine, ZoneKind::Battlefield, None, "Worker");
    cast(&mut engine, &mut driver, "Boost", Some(source));
    assert_eq!(power(&engine, source), 4);
    assert_eq!(power(&engine, worker), 2);
    cast(&mut engine, &mut driver, DESTROY, Some(worker));
    assert_eq!(engine.stack_objects().len(), 1);
    driver.checkpoint(&engine);
    cast(&mut engine, &mut driver, RETURN, Some(source));
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 24);
    assert_recipient_roots(&engine);
}

#[test]
fn afterlife_creates_one_batch_of_flying_spirits_only_on_death() {
    for (spell, count) in [(DESTROY, 2), (RETURN, 0)] {
        let mut engine = game(111, "Afterlife 2", ZoneKind::Battlefield);
        let mut driver = Driver::new();
        let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        cast(&mut engine, &mut driver, spell, Some(source));
        assert_eq!(engine.stack_objects().len(), usize::from(count != 0));
        if count != 0 {
            driver.checkpoint(&engine);
            super::test_support::assert_recipient_roots(&engine);
            driver.resolve(&mut engine);
        }
        let spirits = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert_eq!(spirits.len(), count);
        for spirit in spirits {
            assert_eq!(power(&engine, *spirit), 1);
            assert_eq!(engine.controller(*spirit), Some(PLAYER));
            assert!(engine.object_has_keyword(*spirit, "Flying"));
        }
        super::test_support::assert_recipient_roots(&engine);
    }
}

#[test]
fn a_dies_trigger_counts_the_counters_on_the_departing_creature() {
    use super::test_support::assert_recipient_roots;
    for quantity in [0, 2] {
        let mut engine = game_with(
            112,
            "When this creature dies, create a 1/1 colorless Thopter artifact creature token with flying for each +1/+1 counter on it.",
            ZoneKind::Battlefield,
            false,
            &[extra(
                "Growth",
                "Instant",
                "Put two +1/+1 counters on target creature.",
                PLAYER,
                ZoneKind::Hand,
            )],
        );
        let mut driver = Driver::new();
        let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
        if quantity > 0 {
            cast(&mut engine, &mut driver, "Growth", Some(source));
            assert_eq!(power(&engine, source), 4);
        }
        cast(&mut engine, &mut driver, DESTROY, Some(source));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let thopters = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert_eq!(thopters.len(), quantity);
        for token in thopters {
            assert!(engine.object_has_keyword(*token, "Flying"));
            assert_eq!(engine.controller(*token), Some(PLAYER));
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_damage_trigger_keeps_the_amount_after_lethal_damage() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game_with(
        113,
        "Whenever this creature is dealt damage, create that many 1/1 green Insect creature tokens with flying.",
        ZoneKind::Battlefield,
        false,
        &[extra(
            "Generic Damage Spell",
            "Instant",
            "Generic Damage Spell deals 3 damage to target creature.",
            PLAYER,
            ZoneKind::Hand,
        )],
    );
    let mut driver = Driver::new();
    let victim = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    let spell = named(
        &engine,
        ZoneKind::Hand,
        Some(PLAYER),
        "Generic Damage Spell",
    );
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(victim));
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    named(&engine, ZoneKind::Graveyard, Some(PLAYER), SOURCE);
    assert_eq!(engine.stack_objects().len(), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    let insects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(insects.len(), 3);
    assert!(
        insects
            .iter()
            .all(|id| engine.object_has_keyword(*id, "Flying"))
    );
    assert_recipient_roots(&engine);
}

#[test]
fn combat_damage_draws_that_many_for_the_source_controller() {
    use super::test_support::assert_recipient_roots;
    let mut engine = game(
        114,
        "Whenever this creature deals combat damage to a player, draw that many cards.",
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let before = hand(&engine, PLAYER);
    let source = named(&engine, ZoneKind::Battlefield, None, SOURCE);
    super::test_support::declare_attack(&mut engine, &mut driver, source);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(life(&engine, OPPONENT), 18);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(hand(&engine, PLAYER), before + 2);
    assert_recipient_roots(&engine);
}

#[test]
fn a_cast_trigger_keeps_the_caster_separate_from_the_controller() {
    use super::test_support::assert_recipient_roots;
    let others = [extra(
        SPARK,
        "Instant",
        "Draw a card.",
        OPPONENT,
        ZoneKind::Hand,
    )];
    for (seed, text, gained) in [
        (
            115,
            "Whenever an opponent casts a noncreature spell, that player loses 2 life and you gain 2 life.",
            2,
        ),
        (
            116,
            "Whenever a player casts a spell, this creature deals 2 damage to that player.",
            0,
        ),
    ] {
        let mut engine = game_with(seed, text, ZoneKind::Battlefield, false, &others);
        let mut driver = Driver::new();
        opponents_main(&mut engine, &mut driver);
        cast_free(&mut engine, &mut driver, OPPONENT, SPARK);
        assert_eq!(engine.stack_objects().len(), 2);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(life(&engine, OPPONENT), 18);
        assert_eq!(life(&engine, PLAYER), 20 + gained);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn an_opponents_draw_trigger_keeps_the_drawer_for_each_card() {
    use super::test_support::assert_recipient_roots;
    let others = [extra(
        SPARK,
        "Instant",
        "Target player draws two cards.",
        PLAYER,
        ZoneKind::Hand,
    )];
    for (seed, text, lost) in [
        (
            117,
            "Whenever an opponent draws a card, that player loses 2 life.",
            4,
        ),
        (
            118,
            "Whenever an opponent draws a card, this creature deals 1 damage to that player.",
            2,
        ),
    ] {
        let mut engine = game_with(seed, text, ZoneKind::Battlefield, false, &others);
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        assert!(engine.stack_objects().is_empty());
        let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), SPARK);
        let before = hand(&engine, OPPONENT);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_eq!(hand(&engine, OPPONENT), before + 2);
        let order = engine.pending_trigger_order_decision().unwrap();
        assert_eq!(order.player, PLAYER);
        let orders = engine
            .project(order.authority)
            .bounded_choice_commands(2)
            .unwrap();
        assert!(orders.complete);
        assert_eq!(orders.choices.len(), 2);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(&mut engine, PLAYER, orders.choices[0].clone());
        assert_eq!(engine.stack_objects().len(), 2);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        resolve_all(&mut engine, &mut driver);
        assert_eq!(life(&engine, PLAYER), 20);
        assert_eq!(life(&engine, OPPONENT), 20 - lost);
        assert_recipient_roots(&engine);
    }
}

/// Rules 608.2h and 701.9b: the player who cast the spell chooses as many
/// cards as the trigger counts, with no target.
#[test]
fn the_caster_discards_a_count_that_the_trigger_reads() {
    let others = [
        extra(
            "Generic Chant",
            "Instant",
            "You gain 1 life.",
            PLAYER,
            ZoneKind::Hand,
        ),
        extra(
            "Generic Chant",
            "Instant",
            "You gain 1 life.",
            OPPONENT,
            ZoneKind::Graveyard,
        ),
        extra(
            "Generic Chant",
            "Instant",
            "You gain 1 life.",
            OPPONENT,
            ZoneKind::Graveyard,
        ),
        extra("First Card", "Creature — Bird", "", PLAYER, ZoneKind::Hand),
        extra("Second Card", "Creature — Bird", "", PLAYER, ZoneKind::Hand),
    ];
    let mut engine = game_with(
        98,
        "Whenever a player casts a spell, that player discards X cards, where X is the number of cards in all graveyards with the same name as that spell.",
        ZoneKind::Battlefield,
        false,
        &others,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = named(&engine, ZoneKind::Hand, Some(PLAYER), "Generic Chant");
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let hand = |engine: &MagicEngine| {
        let region = engine.location(ZoneKind::Hand, Some(PLAYER));
        engine.objects_in(region).len()
    };
    let chosen = ["First Card", "Second Card"];
    let cards = chosen.map(|name| named(&engine, ZoneKind::Hand, Some(PLAYER), name));
    // The resolution asks for one card at a time, two times, and no card
    // moves before the last answer.
    driver.next_command = engine.pending_command_id().expect("suspended").0;
    for (card, offered) in cards.into_iter().zip([4, 3]) {
        assert_eq!(hand(&engine), 4);
        let discard = engine
            .pending_object_choice_decision()
            .expect("the caster's choice");
        assert_eq!((discard.player, discard.authority), (PLAYER, PLAYER));
        assert_eq!(discard.candidates.len(), offered);
        let answer = discard.choose(card).expect("an offered card");
        let outcome = driver.submit(&mut engine, PLAYER, answer, String::new());
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_object_choice_decision().is_none());
    assert_eq!(hand(&engine), 2);
    for name in chosen {
        named(&engine, ZoneKind::Graveyard, Some(PLAYER), name);
    }
    // The cast spell stays on the stack below the resolved trigger.
    assert_eq!(engine.stack_objects().len(), 1);
}
