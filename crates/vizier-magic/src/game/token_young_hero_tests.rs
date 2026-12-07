//! Role grants are attached to the host, whose toughness is checked twice.
use super::super::super::{MagicCommand, MagicEngine};
use crate::game::test_support::{CARDS, Driver, change_power_toughness, setup_battlefield};
use vizier_core::{MatchId, ObjectId, PlayerId};

const HOST: &str = "00000000-0000-4000-8000-000000009981";

fn fixture(toughness: i64) -> (MagicEngine, Driver, ObjectId) {
    let host = serde_json::json!({
        "oracle_id": HOST, "name": "Generic Hero Host", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1",
        "toughness": toughness.to_string(), "oracle_text": "",
    });
    let maker = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009982",
        "name": "Generic Hero Maker", "layout": "normal", "type_line": "Sorcery",
        "oracle_text": "Create a Young Hero Role token attached to target creature.",
    });
    let (mut engine, _, driver, creatures, _) = setup_battlefield(
        MatchId(*b"young-hero-role!"),
        &format!("{CARDS}\n{host}\n{maker}"),
        &[HOST],
        &[],
    );
    let host = creatures[0];
    super::create(&mut engine, host, "Young Hero", PlayerId(1));
    (engine, driver, host)
}

fn attack(engine: &mut MagicEngine, driver: &mut Driver, host: ObjectId) {
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![host],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
}

pub(super) fn young_hero_triggers_at_three_but_not_four_and_rechecks_at_resolution() {
    for (toughness, response, expected) in [(2, 0, 3), (3, 0, 4), (4, 0, 4), (3, 1, 4)] {
        let (mut engine, mut driver, host) = fixture(toughness);
        assert_eq!(
            engine
                .current_characteristics(host)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            toughness
        );
        attack(&mut engine, &mut driver, host);
        assert_eq!(
            engine
                .objects_in(engine.location(crate::state::ZoneKind::Stack, None))
                .len(),
            usize::from(toughness <= 3)
        );
        if response != 0 {
            change_power_toughness(&mut engine, host, 0, response);
        }
        if toughness <= 3 {
            driver.resolve(&mut engine);
        }
        assert_eq!(
            engine
                .current_characteristics(host)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            expected
        );
        assert_eq!(
            engine
                .current_characteristics(host)
                .unwrap()
                .power
                .unwrap()
                .get(),
            if toughness <= 3 && response == 0 {
                2
            } else {
                1
            }
        );
    }
}
