use super::super::MagicCommand;
use super::super::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use super::*;
use vizier_core::MatchId;

const EXALTED: &str = "00000000-0000-4000-8000-00000000e083";

fn cards(repeated: bool) -> String {
    let text = if repeated {
        "Exalted\nExalted"
    } else {
        "Exalted"
    };
    let source = serde_json::json!({
        "oracle_id": EXALTED, "name": "Generic Exalted Creature", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "1",
        "oracle_text": text, "keywords": ["Exalted"]
    });
    format!("{CARDS}\n{source}")
}

pub(in crate::game) fn exalted_captures_only_the_controlled_lone_declared_attacker() {
    let (engine, _, _, allies, opponents) = setup_battlefield(
        MatchId(*b"exalted-observe!"),
        &cards(false),
        &[EXALTED, BEARS],
        &[EXALTED, BEARS],
    );
    for attacker in [allies[0], allies[1], opponents[1]] {
        let observed =
            observe_attackers(&engine, &[attacker], PlayerId(2), engine.state.next_event).unwrap();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].controller, engine.controller(attacker).unwrap());
        assert_eq!(
            observed[0].captured,
            [TypedValue::Object(ObjectReference::Live(attacker))]
        );
        assert!(super::super::trigger_capture_schema::valid(
            &observed[0].ability,
            engine.pack.catalog(),
            &observed[0].captured,
        ));
    }
    for attackers in [vec![], vec![allies[0], allies[1]]] {
        assert!(
            observe_attackers(&engine, &attackers, PlayerId(2), engine.state.next_event)
                .unwrap()
                .is_empty()
        );
    }
}

pub(in crate::game) fn exalted_instances_produce_independent_observations() {
    let (engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"exalted-instance"),
        &cards(true),
        &[EXALTED, BEARS],
        &[],
    );
    let observed =
        observe_attackers(&engine, &[allies[1]], PlayerId(2), engine.state.next_event).unwrap();
    assert_eq!(observed.len(), 2);
    assert_ne!(observed[0].ability.id, observed[1].ability.id);
    assert_eq!(observed[0].captured, observed[1].captured);
}

pub(in crate::game) fn exalted_trigger_resolves_after_its_source_leaves() {
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"exalted-depart!!"),
        &cards(false),
        &[EXALTED, BEARS],
        &[],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![allies[1]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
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
    let stats = engine.current_characteristics(allies[1]).unwrap();
    assert_eq!(stats.power, Some(3.into()));
    assert_eq!(stats.toughness, Some(3.into()));
}

pub(in crate::game) fn exalted_does_not_follow_an_attacker_into_a_new_incarnation() {
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"exalted-return!!"),
        &cards(false),
        &[EXALTED, BEARS],
        &[],
    );
    let role = engine.state.objects().get(allies[1]).unwrap().role.clone();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![allies[1]],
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
        .find(|object| {
            *object != allies[0]
                && engine.card_definition(*object) == engine.pack.id_for_oracle(BEARS)
        })
        .unwrap();
    assert_ne!(returned, allies[1]);
    driver.pass_window(&mut engine);
    let stats = engine.current_characteristics(returned).unwrap();
    assert_eq!(stats.power, Some(2.into()));
    assert_eq!(stats.toughness, Some(2.into()));
}

#[test]
fn exalted_counters_follow_live_count_and_preserve_printed_instances() {
    use super::super::test_support::{node_fixture_pack, setup_battlefield_with_pack};

    let printed = serde_json::json!({
        "oracle_id": EXALTED, "name": "Generic Exalted Creature", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "1",
        "oracle_text": "Exalted", "keywords": ["Exalted"]
    });
    let rows = include_str!("../../tests/printed_recipient_roots/emissary_of_soulfire.jsonl");
    let pack = node_fixture_pack(&format!("{rows}{printed}"));
    let (mut game, _, mut driver, allies, opponents) =
        setup_battlefield_with_pack(MatchId([183; 16]), pack, &[EXALTED, BEARS], &[BEARS]);
    let [host, attacker] = allies[..] else {
        panic!("two allies")
    };
    let observe = |game: &super::MagicEngine, attackers: &[vizier_core::ObjectId]| {
        observe_attackers(game, attackers, PlayerId(2), game.state.next_event).unwrap()
    };
    let printed = observe(&game, &[attacker])[0].ability.id;
    let grant = game.pack.catalog().exalted_counter_ability().unwrap();
    assert_ne!(printed, grant);
    for (before, after) in [(0_i64, 2_i64), (2, 1), (1, 0)] {
        let event = MagicEventKind::ObjectCounterChanged {
            object: host,
            kind: super::super::counter_kind::EXALTED_COUNTER,
            before: before.into(),
            after: after.into(),
            by: None,
        };
        let outcome = game.commit(
            driver.meta(&game, PlayerId(1)),
            RulesSource::Rule(RuleTag(997)),
            vec![event],
        );
        assert!(matches!(outcome, super::MagicOutcome::Committed(_)));
        driver.next_command += 1;
        for lone in [host, attacker] {
            let observed = observe(&game, &[lone]);
            assert_eq!(observed.len(), usize::try_from(after).unwrap() + 1);
            assert_eq!(
                observed.iter().filter(|t| t.ability.id == printed).count(),
                1
            );
            assert_eq!(
                observed.iter().filter(|t| t.ability.id == grant).count(),
                usize::try_from(after).unwrap()
            );
            assert!(observed.iter().all(|t| {
                t.source == ObjectReference::Live(host)
                    && t.captured == [TypedValue::Object(ObjectReference::Live(lone))]
            }));
        }
        assert!(observe(&game, &[host, attacker]).is_empty());
        assert!(observe(&game, &opponents).is_empty());
    }
}
