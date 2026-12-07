use super::{
    MagicEngine, MagicOutcome,
    test_support::{self, Driver},
};
use crate::state::{MagicEventKind, ObjectRole, PlayerSpeed, RulesSource, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const SOURCE: &str = "00000000-0000-4000-8000-000000020001";
const ENGINE: &str = "00000000-0000-4000-8000-000000020002";

pub(super) fn max_speed_graveyard_activation_appears_only_at_max_speed() {
    let _verification = crate::state::MemoVerification::enter();
    let source = serde_json::json!({
        "oracle_id": SOURCE,
        "name": "Generic Max Speed Graveyard Source",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": "Creature — Scout",
        "power": "3",
        "toughness": "3",
        "oracle_text": "Start your engines!\nMax speed — {3}, Exile this card from your graveyard: Draw a card.",
        "keywords": ["Start your engines!", "Max speed"]
    });
    let engine_card = serde_json::json!({
        "oracle_id": ENGINE,
        "name": "Generic Start Engines Creature",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Creature",
        "power": "1",
        "toughness": "1",
        "oracle_text": "Start your engines!",
        "keywords": ["Start your engines!"]
    });
    let cards = format!("{}\n{source}\n{engine_card}", test_support::CARDS);
    let (mut engine, _, mut driver, objects, opponents) =
        test_support::setup_battlefield(MatchId([201; 16]), &cards, &[SOURCE, ENGINE], &[SOURCE]);
    driver.enter_main(&mut engine);
    let source = objects[0];
    test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;

    test_support::move_to_zone(
        &mut engine,
        opponents[0],
        ZoneKind::Graveyard,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let other = test_support::object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, SOURCE);
    let source = test_support::object_in(&engine, Some(A), ZoneKind::Graveyard, SOURCE);
    set_speed(&mut engine, &mut driver, A, 3);
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_none()
    );
    set_speed(&mut engine, &mut driver, A, 4);
    assert!(
        engine
            .effective_activated_ability_definition(other, 1)
            .is_none()
    );
    let current = engine.current_characteristics(source).unwrap();
    let available = engine.effective_activated_abilities(source).unwrap();
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_some(),
        "speed={:?}, controller={:?}, current abilities={:?}, effective={:?}",
        engine.player(A).unwrap().speed,
        current.controller,
        current.abilities,
        available
            .iter()
            .map(|(ordinal, ability)| (*ordinal, ability.id))
            .collect::<Vec<_>>()
    );
    set_speed(&mut engine, &mut driver, A, 3);
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_none()
    );
    set_speed(&mut engine, &mut driver, PlayerId(2), 4);
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_none()
    );
    assert!(
        engine
            .effective_activated_ability_definition(other, 1)
            .is_some()
    );
    set_speed(&mut engine, &mut driver, A, 4);
    test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let in_hand = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SOURCE);
    assert!(
        engine
            .effective_activated_ability_definition(in_hand, 1)
            .is_none()
    );
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_none()
    );
    test_support::move_to_zone(
        &mut engine,
        in_hand,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let returned = test_support::object_in(&engine, Some(A), ZoneKind::Graveyard, SOURCE);
    assert_ne!(returned, source);
    assert!(
        engine
            .effective_activated_ability_definition(returned, 1)
            .is_some()
    );
    assert!(
        engine
            .effective_activated_ability_definition(source, 1)
            .is_none()
    );
}

fn set_speed(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, value: u8) {
    let event = MagicEventKind::SpeedChanged {
        game: engine.state.root_game,
        player,
        before: engine.player(player).unwrap().speed,
        after: PlayerSpeed {
            value,
            triggered_turn: None,
        },
    };
    let result = engine.commit_with_state_based(
        driver.meta(engine, A),
        RulesSource::Rule(super::speed::RULE),
        vec![event],
        A,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
}
