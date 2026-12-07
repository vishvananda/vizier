use super::super::MagicCommand;
use super::super::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use super::*;
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-00000000ba71";

fn cards(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Battalion Creature", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "3",
        "oracle_text": text, "keywords": ["Battalion"]
    });
    format!("{CARDS}\n{source}")
}

pub(in crate::game) fn assert_battalion_contract() {
    battalion_observes_source_and_two_or_more_simultaneous_attackers_once();
    battalion_keeps_its_trigger_when_a_companion_leaves_in_response();
}

fn battalion_observes_source_and_two_or_more_simultaneous_attackers_once() {
    let source = cards(
        "Battalion — Whenever this creature and at least two other creatures attack, put a +1/+1 counter on this creature.",
    );
    let (engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"battalion-count!"),
        &source,
        &[SUBJECT, BEARS, BEARS, BEARS],
        &[],
    );
    for (attackers, count) in [
        (vec![], 0),
        (vec![allies[0]], 0),
        (vec![allies[0], allies[1]], 0),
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
            assert!(super::super::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
    }
}

fn battalion_keeps_its_trigger_when_a_companion_leaves_in_response() {
    let source = cards(
        "Battalion — Whenever this creature and at least two other creatures attack, put a +1/+1 counter on this creature.",
    );
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"battalion-leave!"),
        &source,
        &[SUBJECT, BEARS, BEARS],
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

#[test]
fn concurrent_battalion_pumps_do_not_follow_a_reentered_source() {
    super::pack_tactics::tests::assert_contract();
    super::training::tests::assert_contract();
    let clause = "Battalion — Whenever this creature and at least two other creatures attack, this creature gets +5/+5 until end of turn.";
    let source = cards(&format!("{clause}\n{clause}"));
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"battalion-return"),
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
        (Some(11.into()), Some(13.into())),
        "surviving source resolves both triggers after companion leaves"
    );
}
