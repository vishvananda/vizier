use super::super::super::combat_partition::observe_attackers;
use super::super::*;
use crate::game::MagicCommand;
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-000000007a11";

fn cards(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Training Creature", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "3",
        "oracle_text": text, "keywords": ["Training"]
    });
    format!("{CARDS}\n{source}")
}

fn training_observes_only_source_and_strictly_greater_simultaneous_power() {
    let source = cards("Training");
    let (engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"training-count!!"),
        &source,
        &[SUBJECT, BEARS, BEARS, BEARS],
        &[],
    );
    for (attackers, count) in [
        (vec![], 0),
        (vec![allies[0]], 0),
        (vec![allies[0], allies[1]], 1),
        (vec![allies[0], allies[1], allies[2]], 1),
        (allies.clone(), 1),
        (vec![allies[1], allies[2], allies[3]], 0),
    ] {
        let observed =
            observe_attackers(&engine, &attackers, PlayerId(2), engine.state.next_event).unwrap();
        assert_eq!(observed.len(), count);
        for trigger in observed {
            assert_eq!(trigger.source, ObjectReference::Live(allies[0]));
            assert!(trigger.captured.is_empty());
            assert!(crate::game::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
    }
}

fn training_keeps_its_trigger_when_a_companion_leaves_in_response() {
    let source = cards("Training");
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"training-leave!!"),
        &source,
        &[SUBJECT, BEARS],
        &[],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: allies.clone(),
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
    driver.pass_window(&mut engine);
    let stats = engine.current_characteristics(allies[0]).unwrap();
    assert_eq!(stats.power, Some(2.into()));
    assert_eq!(stats.toughness, Some(4.into()));
}

fn training_equal_power_and_repeated_instances() {
    let source = cards("Training\nTraining");
    let (engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"training-repeat!"),
        &source,
        &[SUBJECT, SUBJECT, BEARS],
        &[],
    );
    assert!(
        observe_attackers(&engine, &allies[..2], PlayerId(2), engine.state.next_event)
            .unwrap()
            .is_empty()
    );
    let triggers =
        observe_attackers(&engine, &allies, PlayerId(2), engine.state.next_event).unwrap();
    assert_eq!(triggers.len(), 4);
    for source in &allies[..2] {
        assert_eq!(
            triggers
                .iter()
                .filter(|t| t.source == ObjectReference::Live(*source))
                .count(),
            2
        );
    }
}

fn training_counters_do_not_follow_a_reentered_source() {
    let clause = "Training";
    let source = cards(&format!("{clause}\n{clause}"));
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"training-return!"),
        &source,
        &[SUBJECT, SUBJECT, BEARS],
        &[],
    );
    let observed =
        observe_attackers(&engine, &allies, PlayerId(2), engine.state.next_event).unwrap();
    assert_eq!(
        observed.len(),
        4,
        "each source has two independent triggers"
    );
    for subject in &allies[..2] {
        assert_eq!(
            observed
                .iter()
                .filter(|trigger| trigger.source == ObjectReference::Live(*subject))
                .count(),
            2
        );
    }
    let role = engine.state.objects().get(allies[0]).unwrap().role.clone();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: allies.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    let pending = engine
        .pending_trigger_order_decision()
        .expect("four triggers need ordering");
    let player = pending.player;
    let command = pending.choose(pending.candidates.clone()).unwrap();
    driver.commit(&mut engine, player, command);
    move_to_zone(
        &mut engine,
        allies[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    let departed = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        role,
        901,
    );
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            *object != allies[1]
                && engine.card_definition(*object) == engine.pack.id_for_oracle(SUBJECT)
        })
        .unwrap();
    assert_ne!(returned, allies[0]);
    for _ in 0..4 {
        driver.pass_window(&mut engine);
    }
    let stats = engine.current_characteristics(returned).unwrap();
    assert_eq!(
        (stats.power, stats.toughness),
        (Some(1.into()), Some(3.into()))
    );
    let stats = engine.current_characteristics(allies[1]).unwrap();
    assert_eq!(
        (stats.power, stats.toughness),
        (Some(3.into()), Some(5.into())),
        "surviving source resolves both triggers after companion leaves"
    );
}

fn training_reads_power_after_attackers_tap() {
    const ANTHEM: &str = "00000000-0000-4000-8000-000000007a12";
    const VIGILANT: &str = "00000000-0000-4000-8000-000000007a13";
    let anthem = serde_json::json!({
        "oracle_id": ANTHEM, "name": "Generic Untapped Anthem", "layout": "normal",
        "type_line": "Enchantment", "mana_cost": "{0}",
        "oracle_text": "Untapped creatures you control get +2/+0."
    });
    let companion = serde_json::json!({
        "oracle_id": VIGILANT, "name": "Generic Vigilant Companion", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "0", "toughness": "4",
        "oracle_text": "Vigilance", "keywords": ["Vigilance"]
    });
    for (text, companion_id, expected) in [
        ("Training", VIGILANT, (2, 4)),
        ("Training\nVigilance", BEARS, (3, 3)),
    ] {
        let source = format!("{}\n{anthem}\n{companion}", cards(text));
        let (mut engine, _, mut driver, allies, _) = setup_battlefield(
            MatchId(*b"training-tapped!"),
            &source,
            &[SUBJECT, companion_id, ANTHEM],
            &[],
        );
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: allies[..2].to_vec(),
                defender: PlayerId(2),
                bands: Vec::new(),
            },
        );
        driver.pass_window(&mut engine);
        let stats = engine.current_characteristics(allies[0]).unwrap();
        assert_eq!(
            (stats.power, stats.toughness),
            (Some(expected.0.into()), Some(expected.1.into())),
            "{text}"
        );
    }
}

pub(in crate::game) fn assert_contract() {
    training_observes_only_source_and_strictly_greater_simultaneous_power();
    training_keeps_its_trigger_when_a_companion_leaves_in_response();
    training_equal_power_and_repeated_instances();
    training_reads_power_after_attackers_tap();
    training_counters_do_not_follow_a_reentered_source();
}
