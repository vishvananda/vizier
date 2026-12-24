//! A node-lowered activated ability: its costs are paid as it is activated
//! (rule 602.2), its limits are checked then (rule 602.5), a mana ability
//! resolves at once (rule 605.3a), and an effect on its source acts only
//! while the source is the same object (rule 400.7).

use super::test_support::{
    BEARS, CARDS, Driver, FOREST, oracle_fixture_pack, setup_battlefield_with_pack,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const RELIC: &str = "00000000-0000-4000-8000-00000000a101";

/// A game in the first player's main phase. The first player controls two
/// Forests and a relic with `text`; the second, two Forests and bears.
fn game(seed: u8, type_line: &str, text: &str) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let mut relic = serde_json::json!({
        "oracle_id": RELIC, "name": "Generic Node Relic", "layout": "normal",
        "mana_cost": "{0}", "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    if type_line.starts_with("Creature") {
        relic["power"] = "1".into();
        relic["toughness"] = "1".into();
    }
    let line = |oracle| {
        CARDS
            .lines()
            .find(|line| line.contains(oracle))
            .expect("fixture card")
    };
    let pack = oracle_fixture_pack(&format!("{relic}\n{}\n{}", line(FOREST), line(BEARS)));
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId([seed; 16]), pack, &[RELIC], &[BEARS]);
    driver.enter_main(&mut engine);
    (engine, driver, first[0], second[0])
}

fn activate(source: ObjectId, ability_ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal,
        },
    }
}

/// The objects `player` owns in `zone`: a region of their own, or their
/// share of a shared zone.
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

fn life(engine: &MagicEngine, player: PlayerId) -> i64 {
    engine.player(player).expect("player").life.get()
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        &engine.state.objects().get(object).expect("object").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    )
}

/// Activate a Forest's mana ability, which adds its mana at once. The
/// relic is not a mana source in these games.
fn tap_forest(engine: &mut MagicEngine, driver: &mut Driver) -> ObjectId {
    let ability = *engine
        .available_mana_abilities(PLAYER)
        .first()
        .expect("Forest mana ability");
    driver.commit(
        engine,
        PLAYER,
        MagicCommand::ActivateManaAbility {
            activation: ability,
        },
    );
    ability.source
}

/// Submit `command` and require that the engine refuses it.
fn refused(engine: &mut MagicEngine, driver: &mut Driver, command: MagicCommand) {
    let outcome = driver.submit(engine, PLAYER, command, String::new());
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    driver.next_command += 1;
}

/// Mana from a Forest pays the relic's cost, the relic taps as a cost and
/// its damage goes to the chosen target.
#[test]
fn a_mana_ability_pays_for_a_tapped_targeted_ability() {
    let (mut engine, mut driver, relic, bears) = game(
        1,
        "Artifact",
        "{1}, {T}: This artifact deals 2 damage to target creature.",
    );
    let forest = tap_forest(&mut engine, &mut driver);
    assert!(tapped(&engine, forest));
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    let MagicOutcome::Suspended(decision) =
        driver.submit(&mut engine, PLAYER, activate(relic, 0), String::new())
    else {
        panic!("target decision");
    };
    let choice = decision
        .choose_single(Target::Object(bears))
        .expect("legal target");
    driver.commit(&mut engine, PLAYER, choice);
    assert!(tapped(&engine, relic));
    assert!(engine.player(PLAYER).expect("player").mana.is_empty());
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 1);
    // A tapped source cannot pay {T} again.
    refused(&mut engine, &mut driver, activate(relic, 0));
}

/// The source is sacrificed or exiled as the cost is paid, before the
/// ability resolves.
#[test]
fn sacrifice_and_exile_costs_move_the_source_as_it_is_activated() {
    let (mut engine, mut driver, relic, _) =
        game(2, "Artifact", "Sacrifice this artifact: Draw a card.");
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand + 1);

    let (mut engine, mut driver, relic, _) =
        game(3, "Artifact", "Exile this artifact: You gain 3 life.");
    let exile = count(&engine, PLAYER, ZoneKind::Exile);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    assert_eq!(count(&engine, PLAYER, ZoneKind::Exile), exile + 1);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);
}

/// An ability activated only as a sorcery waits for an empty stack in its
/// controller's main phase.
#[test]
fn sorcery_timing_waits_for_an_empty_stack() {
    let (mut engine, mut driver, relic, _) = game(
        4,
        "Artifact",
        "{0}: You gain 1 life. Activate only as a sorcery.",
    );
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    refused(&mut engine, &mut driver, activate(relic, 0));
    driver.resolve(&mut engine);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 22);
}

/// An ability activated only once each turn is available again on a later
/// turn.
#[test]
fn once_each_turn_resets_on_the_next_turn() {
    let (mut engine, mut driver, relic, _) = game(
        5,
        "Artifact",
        "{0}: You gain 1 life. Activate only once each turn.",
    );
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    refused(&mut engine, &mut driver, activate(relic, 0));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 22);
}

/// An effect on the source changes it until end of turn, and an untap
/// effect untaps it.
#[test]
fn source_effects_pump_and_untap_the_source() {
    let (mut engine, mut driver, relic, _) = game(
        6,
        "Creature — Construct",
        "{0}: This creature gets +2/+1 until end of turn.",
    );
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    let characteristics = engine.current_characteristics(relic).expect("relic");
    assert_eq!(characteristics.power.expect("power").get(), 3);
    assert_eq!(characteristics.toughness.expect("toughness").get(), 2);
    driver.finish_turn(&mut engine);
    let characteristics = engine.current_characteristics(relic).expect("relic");
    assert_eq!(characteristics.power.expect("power").get(), 1);

    let (mut engine, mut driver, relic, _) = game(
        7,
        "Artifact",
        "{T}: You gain 1 life.\n{0}: Untap this artifact.",
    );
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    assert!(tapped(&engine, relic));
    driver.commit(&mut engine, PLAYER, activate(relic, 1));
    driver.resolve(&mut engine);
    assert!(!tapped(&engine, relic));
}

/// A source that left the battlefield is a new object; the second
/// ability's effect on it does nothing.
#[test]
fn an_effect_on_a_source_that_left_does_nothing() {
    let (mut engine, mut driver, relic, _) = game(
        8,
        "Artifact",
        "{0}: Return this artifact to its owner's hand.",
    );
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand + 1);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand + 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Battlefield), 2);
}

/// Activate `source`'s ability and choose `chosen` for the objects its cost
/// takes (sacrificed or discarded), then require that the engine commits.
fn pay_activation(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    source: ObjectId,
    ability_ordinal: u32,
    chosen: Vec<ObjectId>,
) {
    let outcome = driver.submit(
        engine,
        PLAYER,
        activate(source, ability_ordinal),
        String::new(),
    );
    match outcome {
        MagicOutcome::SuspendedPayment(pending) => driver.commit(
            engine,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: crate::ManaPaymentChoice::AutoPay { sacrifices: chosen },
            },
        ),
        MagicOutcome::Committed(_) => driver.next_command += 1,
        other => panic!("activation: {other:?}"),
    }
}

/// The first player's permanents other than `relic`.
fn permanents(engine: &MagicEngine, relic: ObjectId) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| *object != relic && engine.controller(*object) == Some(PLAYER))
        .collect()
}

/// "Sacrifice a land" takes a land its controller controls as the ability is
/// activated, before it resolves (rule 602.2b). "Another" excludes the
/// source, and an activation with nothing to sacrifice is refused (rule
/// 118.3).
#[test]
fn a_sacrifice_cost_takes_another_permanent_as_the_ability_is_activated() {
    let (mut engine, mut driver, relic, _) =
        game(10, "Artifact", "Sacrifice a land: You gain 3 life.");
    let forest = permanents(&engine, relic)[0];
    let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
    pay_activation(&mut engine, &mut driver, relic, 0, vec![forest]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
    assert_eq!(permanents(&engine, relic).len(), 1);
    assert_eq!(life(&engine, PLAYER), 20);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);

    // The player controls no creature, and the opponent's bears are not
    // theirs to sacrifice.
    let (mut engine, mut driver, relic, _) =
        game(11, "Artifact", "Sacrifice a creature: You gain 3 life.");
    refused(&mut engine, &mut driver, activate(relic, 0));
    assert_eq!(permanents(&engine, relic).len(), 2);

    // "Another artifact" cannot be the source, which is the only artifact.
    let (mut engine, mut driver, relic, _) = game(
        12,
        "Artifact",
        "Sacrifice another artifact: You gain 3 life.",
    );
    refused(&mut engine, &mut driver, activate(relic, 0));
    let (mut engine, mut driver, relic, _) =
        game(13, "Artifact", "Sacrifice an artifact: You gain 3 life.");
    let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
    pay_activation(&mut engine, &mut driver, relic, 0, vec![relic]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);
}

/// "Discard a card" moves a card of the hand to the graveyard as the ability
/// is activated (rule 701.9a); without a card to discard the activation is
/// refused.
#[test]
fn a_discard_cost_takes_a_card_from_the_hand_as_the_ability_is_activated() {
    let (mut engine, mut driver, relic, _) = game(
        14,
        "Artifact",
        "{0}: Draw a card.\nDiscard a card: You gain 3 life.",
    );
    // Empty the hand, then draw the one card the cost discards.
    while count(&engine, PLAYER, ZoneKind::Hand) > 0 {
        let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))[0];
        pay_activation(&mut engine, &mut driver, relic, 1, vec![card]);
        driver.resolve(&mut engine);
    }
    let life_before = life(&engine, PLAYER);
    refused(&mut engine, &mut driver, activate(relic, 1));
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))[0];
    let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
    pay_activation(&mut engine, &mut driver, relic, 1, vec![card]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 0);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
    assert_eq!(life(&engine, PLAYER), life_before);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), life_before + 3);
}

/// "Remove a +1/+1 counter from this creature" takes the counter as the
/// ability is activated, and a source without one cannot activate it.
#[test]
fn a_counter_removal_cost_takes_a_counter_from_the_source() {
    let (mut engine, mut driver, relic, _) = game(
        15,
        "Creature — Construct",
        "{0}: Put a +1/+1 counter on this creature.\nRemove a +1/+1 counter from this creature: You gain 3 life.",
    );
    refused(&mut engine, &mut driver, activate(relic, 1));
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    let power = |engine: &MagicEngine| {
        engine
            .current_characteristics(relic)
            .expect("relic")
            .power
            .expect("power")
            .get()
    };
    assert_eq!(power(&engine), 2);
    driver.commit(&mut engine, PLAYER, activate(relic, 1));
    assert_eq!(power(&engine), 1);
    assert_eq!(life(&engine, PLAYER), 20);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);
    refused(&mut engine, &mut driver, activate(relic, 1));
}

/// "Pay 3 life" is paid as the ability is activated; a player cannot pay
/// more life than they have (rule 119.4).
#[test]
fn a_life_cost_is_paid_as_the_ability_is_activated() {
    let (mut engine, mut driver, relic, _) = game(16, "Artifact", "Pay 3 life: Draw a card.");
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    assert_eq!(life(&engine, PLAYER), 17);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand + 1);

    let (mut engine, mut driver, relic, _) = game(17, "Artifact", "Pay 30 life: Draw a card.");
    refused(&mut engine, &mut driver, activate(relic, 0));
    assert_eq!(life(&engine, PLAYER), 20);
}

/// A timing window or a condition on the activator's objects is checked as
/// the ability is activated (rule 602.5b).
#[test]
fn an_activation_window_and_condition_are_checked_when_activating() {
    let (mut engine, mut driver, relic, _) = game(
        18,
        "Artifact",
        "{0}: You gain 3 life. Activate only during your upkeep.",
    );
    refused(&mut engine, &mut driver, activate(relic, 0));
    let (mut engine, mut driver, relic, _) = game(
        19,
        "Artifact",
        "{0}: You gain 3 life. Activate only if you control three or more lands.",
    );
    refused(&mut engine, &mut driver, activate(relic, 0));
    let (mut engine, mut driver, relic, _) = game(
        20,
        "Artifact",
        "{0}: You gain 3 life. Activate only if you control two or more lands.",
    );
    driver.commit(&mut engine, PLAYER, activate(relic, 0));
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);
}

/// A Wizard can tap to pay Azami's cost without a tap symbol even on
/// the turn it entered. An opponent's Wizard cannot pay the cost.
#[test]
fn azami_taps_a_controlled_wizard_before_drawing() {
    const AZAMI: &str = "0f8b97fe-3e5e-47c2-9a9d-7f77482aa159";
    let source = include_str!("../../../../fixtures/cards/sets/CHK/candidates.jsonl")
        .lines()
        .find(|line| line.contains(AZAMI))
        .unwrap();
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = super::test_support::node_fixture_pack(&format!("{source}\n{forest}"));
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId([74; 16]), pack, &[AZAMI], &[AZAMI]);
    driver.enter_main(&mut engine);
    let hand = count(&engine, PLAYER, ZoneKind::Hand);
    super::test_support::assert_recipient_roots(&engine);
    pay_activation(&mut engine, &mut driver, first[0], 0, vec![first[0]]);
    assert!(tapped(&engine, first[0]));
    assert!(!tapped(&engine, second[0]));
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand);
    super::test_support::assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hand + 1);
    refused(&mut engine, &mut driver, activate(first[0], 0));
    super::test_support::assert_recipient_roots(&engine);
}

/// Rule 606.3 counts loyalty activations of the permanent, including
/// activations of a different ability. The signed cost is paid before
/// the ability resolves (rule 606.4).
#[test]
fn loyalty_abilities_share_the_limit_and_pay_before_resolution() {
    use super::test_support::{assert_recipient_roots, node_fixture_pack, object_in};
    use crate::state::LOYALTY_COUNTER;
    let source = serde_json::json!({
        "oracle_id": RELIC, "name": "Relic Keeper", "layout":"normal", "mana_cost":"{0}",
        "type_line":"Legendary Planeswalker", "loyalty":"3",
        "oracle_text":"+2: Create a 1/1 green Elf Druid creature token with \"{T}: Add {G}.\"\n−4: You gain 2 life.\nRelic Keeper can be your commander.",
    });
    let pack = node_fixture_pack(&source.to_string());
    let id = pack.id_for_oracle(RELIC).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-loyalty-001"),
        [58; 32],
        pack,
        [(PLAYER, vec![id; 12]), (OPPONENT, vec![id; 12])],
        1,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, RELIC);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
    driver.resolve(&mut engine);
    let walker = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    let loyalty = |engine: &MagicEngine| {
        engine.state.objects().get(walker).unwrap().counters[&LOYALTY_COUNTER].get()
    };
    assert_eq!(loyalty(&engine), 3);
    refused(&mut engine, &mut driver, activate(walker, 1));
    driver.commit(&mut engine, PLAYER, activate(walker, 0));
    assert_eq!(loyalty(&engine), 5);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Battlefield), 2);
    refused(&mut engine, &mut driver, activate(walker, 1));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    let elf = engine.available_mana_abilities(PLAYER)[0];
    assert_ne!(elf.source, walker);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateManaAbility { activation: elf },
    );
    assert!(tapped(&engine, elf.source));
    driver.commit(&mut engine, PLAYER, activate(walker, 1));
    assert_eq!(loyalty(&engine), 1);
    assert_eq!(life(&engine, PLAYER), 20);
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 22);
    assert_recipient_roots(&engine);
}

/// Sacrifice pays the cost before resolution. The damage reads the last
/// known power of that object, with a negative result treated as zero.
#[test]
fn sacrificed_source_power_is_read_after_the_cost() {
    for (boost, damage) in [("+2/+1", 3), ("-3/+0", 0)] {
        let relic = serde_json::json!({
            "oracle_id": RELIC, "name": "Generic Node Relic", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Creature", "power": "1", "toughness": "1",
            "oracle_text": format!("{{0}}: This creature gets {boost} until end of turn.\nSacrifice this creature: It deals damage equal to its power to any target."),
            "keywords": [],
        });
        let line = |oracle| CARDS.lines().find(|line| line.contains(oracle)).unwrap();
        let pack = super::test_support::node_fixture_pack(&format!(
            "{relic}\n{}\n{}",
            line(FOREST),
            line(BEARS)
        ));
        let (mut engine, _, mut driver, first, _) =
            setup_battlefield_with_pack(MatchId([89; 16]), pack, &[RELIC], &[BEARS]);
        driver.enter_main(&mut engine);
        let source = first[0];
        driver.commit(&mut engine, PLAYER, activate(source, 0));
        driver.resolve(&mut engine);
        let graveyard = count(&engine, PLAYER, ZoneKind::Graveyard);
        let MagicOutcome::Suspended(decision) =
            driver.submit(&mut engine, PLAYER, activate(source, 1), String::new())
        else {
            panic!("target decision");
        };
        let choice = decision
            .choose_single(Target::Player(OPPONENT))
            .expect("legal target");
        driver.commit(&mut engine, PLAYER, choice);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), graveyard + 1);
        driver.resolve(&mut engine);
        assert_eq!(life(&engine, OPPONENT), 20 - damage);
        super::test_support::assert_recipient_roots(&engine);
    }
}

#[test]
fn doubling_freezes_both_current_characteristics_with_their_signs() {
    let (mut engine, mut driver, source, _) = game(
        93,
        "Creature — Construct",
        "{0}: This creature gets -3/+2 until end of turn.\n{0}: Double this creature's power and toughness until end of turn.",
    );
    for (ordinal, expected) in [(0, (-2, 3)), (1, (-4, 6)), (1, (-8, 12))] {
        driver.commit(&mut engine, PLAYER, activate(source, ordinal));
        driver.resolve(&mut engine);
        let current = engine.current_characteristics(source).unwrap();
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            expected
        );
        super::test_support::assert_recipient_roots(&engine);
    }
    driver.finish_turn(&mut engine);
    let current = engine.current_characteristics(source).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (1, 1)
    );
}

#[test]
fn activated_keywords_check_the_specific_permanent_and_ability() {
    use super::test_support::{assert_recipient_roots, node_fixture_pack};
    use crate::CommandRejection;

    let card = serde_json::json!({
        "oracle_id": RELIC, "name": "Ability Probe", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature", "power": "1", "toughness": "3",
        "oracle_text": "Exhaust — {0}: You gain 1 life.\nPower-up — {0}: You gain 2 life.\nBoast — {0}: You gain 3 life.",
        "keywords": ["Exhaust", "Power-up", "Boast"],
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{card}\n{forest}"));
    let (mut engine, _, mut driver, subjects, _) =
        setup_battlefield_with_pack(MatchId([82; 16]), pack, &[RELIC, RELIC], &[]);
    let [first, second] = subjects[..] else {
        panic!("two creatures")
    };
    driver.enter_main(&mut engine);
    for ordinal in [0, 1] {
        driver.commit(&mut engine, PLAYER, activate(first, ordinal));
        driver.resolve(&mut engine);
        driver.rejected(
            &mut engine,
            PLAYER,
            activate(first, ordinal),
            CommandRejection::CannotPay,
        );
    }
    assert_eq!(life(&engine, PLAYER), 23);
    driver.rejected(
        &mut engine,
        PLAYER,
        activate(first, 2),
        CommandRejection::CannotPay,
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::DeclareAttackers {
            attackers: vec![first],
            defender: OPPONENT,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    driver.checkpoint(&engine);
    driver.rejected(
        &mut engine,
        PLAYER,
        activate(second, 2),
        CommandRejection::CannotPay,
    );
    driver.commit(&mut engine, PLAYER, activate(first, 2));
    driver.resolve(&mut engine);
    driver.rejected(
        &mut engine,
        PLAYER,
        activate(first, 2),
        CommandRejection::CannotPay,
    );
    assert_eq!(life(&engine, PLAYER), 26);
    assert_recipient_roots(&engine);
}
