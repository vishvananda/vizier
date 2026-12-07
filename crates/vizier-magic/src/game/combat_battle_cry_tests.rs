use super::super::MagicCommand;
use super::super::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use super::*;
use vizier_core::MatchId;

const BATTLE_CRY: &str = "00000000-0000-4000-8000-00000000b091";

fn cards(repeated: bool) -> String {
    let text = if repeated {
        "Battle cry\nBattle cry"
    } else {
        "Battle cry"
    };
    let source = serde_json::json!({
        "oracle_id": BATTLE_CRY, "name": "Generic Attack Support", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "3",
        "oracle_text": text, "keywords": ["Battle Cry"]
    });
    format!("{CARDS}\n{source}")
}

fn only_declared_source_triggers_and_each_instance_is_independent() {
    let (engine, _, _, allies, opponents) = setup_battlefield(
        MatchId(*b"battle-cry-watch"),
        &cards(true),
        &[BATTLE_CRY, BEARS],
        &[BATTLE_CRY],
    );
    for attackers in [vec![], vec![allies[1]]] {
        assert!(
            observe_attackers(&engine, &attackers, PlayerId(2), engine.state.next_event)
                .unwrap()
                .is_empty()
        );
    }
    for attackers in [
        vec![allies[0]],
        vec![allies[0], allies[1]],
        vec![opponents[0]],
    ] {
        let observed =
            observe_attackers(&engine, &attackers, PlayerId(2), engine.state.next_event).unwrap();
        assert_eq!(observed.len(), 2);
        assert_ne!(observed[0].ability.id, observed[1].ability.id);
        assert_eq!(observed[0].source, ObjectReference::Live(attackers[0]));
        for trigger in observed {
            assert!(super::super::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
    }
}

fn resolves_after_source_leaves_and_expires_at_cleanup() {
    let (mut engine, _, mut driver, allies, opponents) = setup_battlefield(
        MatchId(*b"battle-cry-leave"),
        &cards(false),
        &[BATTLE_CRY, BEARS, BEARS],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![allies[0], allies[1]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    assert_eq!(
        engine.current_characteristics(allies[1]).unwrap().power,
        Some(2.into())
    );
    move_to_zone(
        &mut engine,
        allies[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    driver.pass_window(&mut engine);
    for (object, power) in [(allies[1], 3), (allies[2], 2), (opponents[0], 2)] {
        let stats = engine.current_characteristics(object).unwrap();
        assert_eq!(stats.power, Some(power.into()));
        assert_eq!(stats.toughness, Some(2.into()));
    }
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.current_characteristics(allies[1]).unwrap().power,
        Some(2.into())
    );
}

fn selection_occurs_at_resolution_and_does_not_follow_new_incarnations() {
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"battle-cry-timed"),
        &cards(false),
        &[BATTLE_CRY, BEARS],
        &[],
    );
    let role = engine.state.objects().get(allies[1]).unwrap().role.clone();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![allies[0], allies[1]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    move_to_zone(
        &mut engine,
        allies[1],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    let departed = engine.objects_in(graveyard)[0];
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        role,
        901,
    );
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let returned = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(BEARS))
        .unwrap();
    driver.pass_window(&mut engine);
    assert_ne!(returned, allies[1]);
    assert_eq!(
        engine.current_characteristics(returned).unwrap().power,
        Some(2.into())
    );
    assert_eq!(
        engine.current_characteristics(allies[0]).unwrap().power,
        Some(1.into())
    );
}

// Invoked by the retained combat trigger contract test.
pub(in crate::game) fn assert_battle_cry_contract() {
    only_declared_source_triggers_and_each_instance_is_independent();
    resolves_after_source_leaves_and_expires_at_cleanup();
    selection_occurs_at_resolution_and_does_not_follow_new_incarnations();
}
