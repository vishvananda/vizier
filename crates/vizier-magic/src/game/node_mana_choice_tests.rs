//! A node-lowered mana ability with a choice: the controller picks one of
//! the printed kinds as the ability is activated, and the ability adds that
//! mana at once without using the stack (rule 605.1a, 605.3a).

use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use super::{MagicCommand, MagicEngine, MatchId, PlayerId};
use crate::state::ZoneKind;
use crate::state::{ManaCombination, ManaKind, ManaPick};
use crate::{MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup};
use vizier_core::ObjectId;

const PLAYER: PlayerId = PlayerId(1);
const RELIC: &str = "00000000-0000-4000-8000-00000000a201";
const SPELL: &str = "00000000-0000-4000-8000-00000000a202";

/// A game in the first main phase. The first player controls a relic with
/// `text` and holds a vanilla creature that costs `spell_cost`.
fn game(seed: u8, text: &str, spell_cost: &str) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    game_with_source(seed, "Artifact", text, spell_cost)
}

fn game_with_source(
    seed: u8,
    type_line: &str,
    text: &str,
    spell_cost: &str,
) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let relic = serde_json::json!({
        "oracle_id": RELIC, "name": "Generic Choice Relic", "layout": "normal",
        "mana_cost": if type_line.starts_with("Land") { "" } else { "{0}" }, "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    let spell = serde_json::json!({
        "oracle_id": SPELL, "name": "Generic Priced Creature", "layout": "normal",
        "mana_cost": spell_cost, "type_line": "Creature — Bear", "oracle_text": "", "keywords": [],
        "power": "1", "toughness": "1",
    });
    let pack = node_fixture_pack(&format!("{relic}\n{spell}"));
    let card = |oracle, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("card definition"),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(RELIC, ZoneKind::Battlefield),
        card(SPELL, ZoneKind::Hand),
    ];
    let engine = MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let relic = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    (engine, Driver::new(), relic, spell)
}

fn activation(source: ObjectId, kind: Option<ManaKind>) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: kind.map(Into::into),
            sacrifice: None,
            counters_removed: None,
        },
    }
}

/// Submit `command` and require that the engine refuses it.
fn refused(engine: &mut MagicEngine, driver: &mut Driver, command: MagicCommand) {
    let outcome = driver.submit(engine, PLAYER, command, String::new());
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    driver.next_command += 1;
}

/// The mana in the pool, one entry for each mana of each unit.
fn pool(engine: &MagicEngine) -> Vec<ManaKind> {
    engine
        .player(PLAYER)
        .expect("player")
        .mana
        .iter()
        .flat_map(|unit| {
            let amount = usize::try_from(unit.amount.get()).expect("a positive amount");
            std::iter::repeat_n(unit.kind, amount)
        })
        .collect()
}

/// Every printed kind is a legal choice, and the ability adds that kind.
fn adds_each_kind(text: &str, kinds: &[ManaKind], amount: usize) {
    for (seed, kind) in (1..).zip(kinds) {
        let (mut engine, mut driver, relic, _) = game(seed, text, "{0}");
        driver.commit(&mut engine, PLAYER, activation(relic, Some(*kind)));
        assert_eq!(pool(&engine), vec![*kind; amount], "{text}: {kind:?}");
        assert!(engine.project(PLAYER).stack.is_empty(), "{text}");
    }
}

/// A kind the ability does not name is refused, and so is no choice at all.
fn refuses_other_kinds(text: &str, others: &[Option<ManaKind>]) {
    for (seed, kind) in (40..).zip(others) {
        let (mut engine, mut driver, relic, _) = game(seed, text, "{0}");
        refused(&mut engine, &mut driver, activation(relic, *kind));
        assert!(pool(&engine).is_empty(), "{text}: {kind:?}");
    }
}

#[test]
fn a_two_color_choice_adds_the_chosen_color() {
    let text = "{T}: Add {R} or {G}.";
    adds_each_kind(text, &[ManaKind::Red, ManaKind::Green], 1);
    refuses_other_kinds(
        text,
        &[
            Some(ManaKind::White),
            Some(ManaKind::Blue),
            Some(ManaKind::Black),
            Some(ManaKind::Colorless),
            None,
        ],
    );
}

#[test]
fn a_three_color_choice_adds_the_chosen_color() {
    let text = "{T}: Add {W}, {U}, or {B}.";
    adds_each_kind(text, &[ManaKind::White, ManaKind::Blue, ManaKind::Black], 1);
    refuses_other_kinds(text, &[Some(ManaKind::Red), Some(ManaKind::Green)]);
}

#[test]
fn any_color_adds_each_of_the_five_colors_but_not_colorless() {
    let text = "{T}: Add one mana of any color.";
    adds_each_kind(
        text,
        &[
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ],
        1,
    );
    refuses_other_kinds(text, &[Some(ManaKind::Colorless)]);
}

#[test]
fn a_choice_with_colorless_adds_colorless() {
    let text = "{T}: Add {C} or {R}.";
    adds_each_kind(text, &[ManaKind::Colorless, ManaKind::Red], 1);
    refuses_other_kinds(text, &[Some(ManaKind::Green)]);
}

/// "Two mana of any one color" adds two mana of the one chosen color.
#[test]
fn a_repeated_choice_adds_the_chosen_color_each_time() {
    let text = "{T}: Add two mana of any one color.";
    adds_each_kind(text, &[ManaKind::Blue, ManaKind::Green], 2);
    refuses_other_kinds(text, &[Some(ManaKind::Colorless)]);
}

/// Alternatives of different amounts add their own amount.
#[test]
fn alternatives_of_different_amounts_add_their_own_amount() {
    let text = "{T}: Add {R} or {G}{G}.";
    let (mut engine, mut driver, relic, _) = game(60, text, "{0}");
    driver.commit(&mut engine, PLAYER, activation(relic, Some(ManaKind::Red)));
    assert_eq!(pool(&engine), [ManaKind::Red]);
    let (mut engine, mut driver, relic, _) = game(61, text, "{0}");
    driver.commit(
        &mut engine,
        PLAYER,
        activation(relic, Some(ManaKind::Green)),
    );
    assert_eq!(pool(&engine), [ManaKind::Green, ManaKind::Green]);
}

/// The tap is paid as the ability is activated, so the source cannot
/// activate again.
#[test]
fn the_choice_ability_taps_its_source() {
    let (mut engine, mut driver, relic, _) = game(70, "{T}: Add {R} or {G}.", "{0}");
    driver.commit(&mut engine, PLAYER, activation(relic, Some(ManaKind::Red)));
    refused(
        &mut engine,
        &mut driver,
        activation(relic, Some(ManaKind::Green)),
    );
    assert_eq!(pool(&engine), [ManaKind::Red]);
}

/// The chosen mana pays a spell's cost, and mana of the other color does not.
#[test]
fn the_chosen_mana_pays_for_a_spell() {
    let text = "{T}: Add {R} or {G}.";
    let (mut engine, mut driver, relic, spell) = game(80, text, "{G}");
    driver.commit(
        &mut engine,
        PLAYER,
        activation(relic, Some(ManaKind::Green)),
    );
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    assert!(pool(&engine).is_empty());
    assert_eq!(engine.project(PLAYER).stack.len(), 1);

    let (mut engine, mut driver, relic, spell) = game(81, text, "{G}");
    driver.commit(&mut engine, PLAYER, activation(relic, Some(ManaKind::Red)));
    refused(
        &mut engine,
        &mut driver,
        MagicCommand::CastSpell { object: spell },
    );
    assert_eq!(pool(&engine), [ManaKind::Red]);
}

/// A mana cost in the activation must be paid, and the committed batches
/// replay to the same state.
#[test]
fn a_choice_ability_with_a_mana_cost_needs_the_mana() {
    let (mut engine, mut driver, relic, _) = game(90, "{1}, {T}: Add {R} or {G}.", "{0}");
    refused(
        &mut engine,
        &mut driver,
        activation(relic, Some(ManaKind::Red)),
    );
    assert!(pool(&engine).is_empty());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

/// A dual land has two separate intrinsic abilities (rule 305.6). Both
/// use the same tap cost, so activating either makes both unavailable.
#[test]
fn a_dual_land_taps_for_either_intrinsic_color_without_a_mana_choice() {
    for (ordinal, expected) in [(0, ManaKind::White), (1, ManaKind::Blue)] {
        let (mut engine, mut driver, land, _) =
            game_with_source(71, "Land — Plains Island", "({T}: Add {W} or {U}.)", "{1}");
        let available = engine.available_mana_abilities(PLAYER);
        assert_eq!(available.len(), 2);
        assert!(
            available
                .iter()
                .all(|ability| ability.source == land && ability.mana_kind.is_none())
        );
        let activation = *available
            .iter()
            .find(|ability| ability.ability_ordinal == ordinal)
            .expect("color");
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
        assert_eq!(pool(&engine), [expected]);
        assert!(engine.project(PLAYER).stack.is_empty());
        assert!(engine.available_mana_abilities(PLAYER).is_empty());
        assert_recipient_roots(&engine);
    }
}

/// A fixed combination credits the entire production as a single mana
/// ability. Choosing a subset or another color is not a legal activation.
#[test]
fn fixed_mana_credits_every_printed_unit_without_a_choice() {
    for (text, expected) in [
        ("{T}: Add {C}{G}.", [ManaKind::Colorless, ManaKind::Green]),
        ("{T}: Add {G}{W}.", [ManaKind::Green, ManaKind::White]),
    ] {
        let (mut engine, mut driver, relic, _) = game(87, text, "{2}");
        let available = engine.available_mana_abilities(PLAYER);
        assert_eq!(available.len(), 1);
        assert!(available[0].mana_kind.is_none());
        assert_recipient_roots(&engine);
        refused(
            &mut engine,
            &mut driver,
            activation(relic, Some(expected[0])),
        );
        assert!(pool(&engine).is_empty());
        driver.commit(&mut engine, PLAYER, activation(relic, None));
        assert_eq!(pool(&engine), expected);
        assert!(engine.project(PLAYER).stack.is_empty());
        assert!(engine.available_mana_abilities(PLAYER).is_empty());
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
    }
}

#[test]
fn the_chosen_color_and_damage_resolve_together_without_the_stack() {
    let text = "{T}: Add {U} or {R}. This land deals 1 damage to you.";
    let (mut engine, mut driver, land, _) = game_with_source(89, "Land", text, "{2}");
    assert_recipient_roots(&engine);
    refused(
        &mut engine,
        &mut driver,
        activation(land, Some(ManaKind::Green)),
    );
    assert!(pool(&engine).is_empty());
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 20);
    assert_recipient_roots(&engine);
    driver.commit(&mut engine, PLAYER, activation(land, Some(ManaKind::Blue)));
    assert_eq!(pool(&engine), [ManaKind::Blue]);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 19);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
    assert!(engine.project(PLAYER).stack.is_empty());
    assert_recipient_roots(&engine);
}

/// A game with three relics, so that "the number of artifacts you control"
/// is three.
fn three_relics(seed: u8, text: &str) -> (MagicEngine, Driver, ObjectId) {
    let relic = serde_json::json!({
        "oracle_id": RELIC, "name": "Generic Choice Relic", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": text, "keywords": [],
    });
    let pack = node_fixture_pack(&relic.to_string());
    let card = PuzzleCard {
        definition: pack.id_for_oracle(RELIC).expect("card definition"),
        owner: PLAYER,
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![card; 3],
        },
    )
    .expect("puzzle");
    let relic = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    (engine, Driver::new(), relic)
}

/// Mana "in any combination" is one activation for each division of it.
#[test]
fn a_combination_of_colors_is_one_activation_for_each_division() {
    let text = "{T}: Add X mana in any combination of {R} and/or {G}, where X is the number of artifacts you control.";
    let pick = |red, green| {
        ManaPick::Combination(ManaCombination::new([0, 0, 0, red, green]).expect("two colors"))
    };
    let (engine, _, relic) = three_relics(90, text);
    let offered: Vec<_> = engine
        .available_priority_mana_abilities(PLAYER)
        .into_iter()
        .filter(|offer| offer.source == relic)
        .filter_map(|offer| offer.mana_kind)
        .collect();
    assert_eq!(
        offered,
        [
            ManaPick::Kind(ManaKind::Red),
            ManaPick::Kind(ManaKind::Green),
            pick(2, 1),
            pick(1, 2),
        ]
    );
    let (mut engine, mut driver, relic) = three_relics(91, text);
    let activate = |mana_kind| MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: relic,
            ability_ordinal: 0,
            mana_kind: Some(mana_kind),
            sacrifice: None,
            counters_removed: None,
        },
    };
    // A division of another amount, and one with another color, are refused.
    refused(&mut engine, &mut driver, activate(pick(1, 1)));
    let white = ManaCombination::new([1, 0, 0, 2, 0]).expect("two colors");
    refused(
        &mut engine,
        &mut driver,
        activate(ManaPick::Combination(white)),
    );
    assert!(pool(&engine).is_empty());
    driver.commit(&mut engine, PLAYER, activate(pick(2, 1)));
    assert_eq!(
        pool(&engine),
        [ManaKind::Red, ManaKind::Red, ManaKind::Green]
    );
    assert_recipient_roots(&engine);
}
