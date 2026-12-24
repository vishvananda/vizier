//! A source-bound temporary exile is one effect (rule 610.3).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000f911";
const FOE: &str = "00000000-0000-4000-8000-00000000f912";
const ALLY: &str = "00000000-0000-4000-8000-00000000f913";

fn game() -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id": SOURCE, "name": "Temporary Exiler", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Human", "oracle_text": "When this creature enters, exile target creature an opponent controls until this creature leaves the battlefield.\nSacrifice this creature: You gain 1 life.", "power": "1", "toughness": "1", "keywords": []});
    let foe = serde_json::json!({"oracle_id": FOE, "name": "Target Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []});
    let ally = serde_json::json!({"oracle_id": ALLY, "name": "Friendly Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []});
    let pack = node_fixture_pack(&format!("{source}\n{foe}\n{ally}"));
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([0xe9; 16]),
        [0xe9; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(SOURCE, PLAYER, ZoneKind::Hand),
                card(FOE, OPPONENT, ZoneKind::Battlefield),
                card(ALLY, PLAYER, ZoneKind::Battlefield),
            ],
        },
    )
    .unwrap();
    (engine, Driver::new())
}

#[test]
fn temporary_exile_returns_the_card_and_does_nothing_if_source_already_left() {
    for leave_early in [false, true] {
        let (mut engine, mut driver) = game();
        let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
        let foe = object_in(&engine, None, ZoneKind::Battlefield, FOE);
        let ally = object_in(&engine, None, ZoneKind::Battlefield, ALLY);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: source },
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let target = engine.pending_target_decision().expect("entry target");
        assert!(target.choose_single(Target::Object(ally)).is_none());
        assert!(target.choose_single(Target::Object(foe)).is_some());
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            PLAYER,
            target.choose_single(Target::Object(foe)).unwrap(),
        );
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        if !leave_early {
            driver.resolve(&mut engine);
            object_in(&engine, None, ZoneKind::Exile, FOE);
            assert_recipient_roots(&engine);
            driver.checkpoint(&engine);
        }
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 1,
                },
            },
        );
        object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, SOURCE);
        driver.resolve(&mut engine);
        if leave_early {
            driver.resolve(&mut engine);
        }
        let returned = object_in(&engine, None, ZoneKind::Battlefield, FOE);
        assert_eq!(engine.owner(returned), Some(OPPONENT));
        assert_eq!(returned == foe, leave_early);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn temporary_exile_respects_tapped_and_mana_value_target_filters() {
    const CHEAP: &str = "00000000-0000-4000-8000-00000000f914";
    const EXPENSIVE: &str = "00000000-0000-4000-8000-00000000f915";
    for text in [
        "When this artifact enters, exile target tapped creature an opponent controls until this artifact leaves the battlefield.",
        "When this artifact enters, exile target creature with mana value 2 or less an opponent controls until this artifact leaves the battlefield.",
    ] {
        let source = serde_json::json!({"oracle_id": SOURCE, "name": "Filtered Exiler", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": text, "keywords": []});
        let cheap = serde_json::json!({"oracle_id": CHEAP, "name": "Small Bear", "layout": "normal", "mana_cost": "{1}", "type_line": "Creature — Bear", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
        let expensive = serde_json::json!({"oracle_id": EXPENSIVE, "name": "Large Bear", "layout": "normal", "mana_cost": "{3}", "type_line": "Creature — Bear", "oracle_text": "", "power": "3", "toughness": "3", "keywords": []});
        let pack = node_fixture_pack(&format!("{source}\n{cheap}\n{expensive}"));
        let card = |oracle: &str, owner, zone, tapped| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([0xea; 16]),
            [0xea; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    card(SOURCE, PLAYER, ZoneKind::Hand, false),
                    card(CHEAP, OPPONENT, ZoneKind::Battlefield, true),
                    card(EXPENSIVE, OPPONENT, ZoneKind::Battlefield, false),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SOURCE);
        let cheap = object_in(&engine, None, ZoneKind::Battlefield, CHEAP);
        let expensive = object_in(&engine, None, ZoneKind::Battlefield, EXPENSIVE);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: source },
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let target = engine.pending_target_decision().expect("filtered target");
        assert!(
            target.choose_single(Target::Object(cheap)).is_some(),
            "{text}"
        );
        assert!(
            target.choose_single(Target::Object(expensive)).is_none(),
            "{text}"
        );
        driver.checkpoint(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            PLAYER,
            target.choose_single(Target::Object(cheap)).unwrap(),
        );
        driver.resolve(&mut engine);
        object_in(&engine, None, ZoneKind::Exile, CHEAP);
        object_in(&engine, None, ZoneKind::Battlefield, EXPENSIVE);
        assert_recipient_roots(&engine);
    }
}
