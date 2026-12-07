use super::evaluator::RuntimeQueries;
use super::test_support::{CARDS, change_power, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(super) fn current_power_control_type_zone_and_phasing_determine_distinct_count() {
    let source = [(-1, "Creature"), (0, "Creature"), (2, "Creature"), (7, "Artifact")]
        .into_iter().enumerate().map(|(index, (power, kind))| serde_json::json!({
            "oracle_id":format!("00000000-0000-4000-8000-{:012}", 9702 + index),
            "name":format!("Generic Distinct Subject {index}"), "layout":"normal",
            "type_line":kind, "oracle_text":if kind == "Artifact" { "{T}: Add {G}." } else { "" }, "power":power.to_string(), "toughness":"9",
        }).to_string()).collect::<Vec<_>>().join("\n");
    let ids = [
        "00000000-0000-4000-8000-000000009702",
        "00000000-0000-4000-8000-000000009703",
        "00000000-0000-4000-8000-000000009704",
        "00000000-0000-4000-8000-000000009705",
    ];
    let (mut engine, _, _, own, _) = setup_battlefield(
        MatchId([97; 16]),
        &format!("{CARDS}\n{source}"),
        &[ids[0], ids[1], ids[1], ids[2], ids[3]],
        &[ids[3], ids[2]],
    );
    let count = |engine: &super::MagicEngine, player| {
        engine
            .rules_query()
            .controlled_creature_distinct_power_count(player)
    };
    assert_eq!(count(&engine, PlayerId(1)), Some(3));
    assert_eq!(count(&engine, PlayerId(2)), Some(1));
    change_power(&mut engine, own[0], 1);
    assert_eq!(count(&engine, PlayerId(1)), Some(2));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(own[3]).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(count(&engine, PlayerId(1)), Some(1));
    move_to_zone(
        &mut engine,
        own[1],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        9,
    );
    assert_eq!(count(&engine, PlayerId(1)), Some(1));
}

pub(super) fn spell_query_observes_its_own_prior_continuous_effect() {
    use super::test_support::object_in;
    const SPELL: &str = "00000000-0000-4000-8000-000000009720";
    const ONE: &str = "00000000-0000-4000-8000-000000009721";
    const TWO: &str = "00000000-0000-4000-8000-000000009722";
    const THREE: &str = "00000000-0000-4000-8000-000000009723";
    for (powers, draws) in [([1, 1, 2], true), ([1, 2, 3], false)] {
        let mut lines = vec![CARDS.to_owned(), serde_json::json!({
            "oracle_id": SPELL, "name": "Generic Coven Resolution", "layout":"normal",
            "mana_cost":"{0}", "type_line":"Instant",
            "oracle_text":"Target creature gets +2/+2 until end of turn.\nCoven — Then if you control three or more creatures with different powers, draw a card.",
        }).to_string()];
        for (index, (oracle, power)) in [ONE, TWO, THREE].into_iter().zip(powers).enumerate() {
            lines.push(
                serde_json::json!({
                    "oracle_id":oracle, "name":format!("Generic Resolution Creature {index}"),
                    "layout":"normal", "mana_cost":"{0}", "type_line":"Creature",
                    "oracle_text":"", "power":power.to_string(), "toughness":"9",
                })
                .to_string(),
            );
        }
        let (mut engine, _, mut driver, own, _) = setup_battlefield(
            MatchId([98; 16]),
            &lines.join("\n"),
            &[ONE, TWO, THREE, SPELL],
            &[],
        );
        let player = PlayerId(1);
        move_to_zone(
            &mut engine,
            own[3],
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            99,
        );
        let forest = object_in(
            &engine,
            None,
            ZoneKind::Battlefield,
            super::test_support::FOREST,
        );
        move_to_zone(
            &mut engine,
            forest,
            ZoneKind::Library,
            Some(player),
            ObjectRole::ZoneCard,
            100,
        );
        let library = engine.location(ZoneKind::Library, Some(player));
        let before = engine.objects_in(library).len();
        let spell = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, player, spell, crate::Target::Object(own[0]));
        driver.resolve(&mut engine);
        assert_eq!(
            engine.objects_in(library).len(),
            before - usize::from(draws)
        );
        assert_eq!(
            engine
                .current_characteristics(own[0])
                .unwrap()
                .power
                .unwrap()
                .get(),
            3
        );
        assert_eq!(
            engine
                .rules_query()
                .controlled_creature_distinct_power_count(player),
            Some(if draws { 3 } else { 2 })
        );
        assert!(engine.in_flight.is_none());
    }
}

#[test]
fn concurrent_coven_grants_bind_each_incarnation_and_expire() {
    use super::MagicEngine;
    use super::test_support::{object_in, recipient_truth};
    const SUBJECT: &str = "00000000-0000-4000-8000-000000009730";
    const ONE: &str = "00000000-0000-4000-8000-000000009731";
    const THREE: &str = "00000000-0000-4000-8000-000000009732";
    let mut lines = vec![CARDS.to_owned()];
    for (oracle, power, text) in [
        (
            SUBJECT,
            2,
            "Coven — At the beginning of combat on your turn, if you control three or more creatures with different powers, this creature gains flying until end of turn.",
        ),
        (ONE, 1, ""),
        (THREE, 3, ""),
    ] {
        lines.push(serde_json::json!({
            "oracle_id": oracle, "name": format!("Generic Coven {power}"), "layout": "normal",
            "type_line": "Creature", "oracle_text": text, "power": power.to_string(), "toughness": "9",
        }).to_string());
    }
    let (mut engine, _, mut driver, own, _) = setup_battlefield(
        MatchId([99; 16]),
        &lines.join("\n"),
        &[SUBJECT, SUBJECT, ONE, THREE],
        &[],
    );
    let role = engine.state.objects().get(own[0]).unwrap().role.clone();
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    let has_flying = |engine: &MagicEngine, object| {
        engine
            .current_characteristics(object)
            .unwrap()
            .keywords
            .contains(&flying)
    };
    driver.pass_window(&mut engine);
    if let Some(pending) = engine.pending_trigger_order_decision() {
        let command = pending.choose(pending.candidates.clone()).unwrap();
        driver.commit(&mut engine, pending.player, command);
    }
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        2
    );
    for _ in 0..2 {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([100; 16]),
                [100; 32],
                engine.pack.clone(),
                &graph,
                &recipient_truth(&engine, &graph),
            )
            .unwrap();
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        }
        driver.resolve(&mut engine);
    }
    assert!(has_flying(&engine, own[0]));
    assert!(has_flying(&engine, own[1]));
    move_to_zone(
        &mut engine,
        own[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        200,
    );
    let departed = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        role,
        201,
    );
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == engine.pack.id_for_oracle(SUBJECT)
                && *object != own[1]
        })
        .unwrap();
    assert_ne!(returned, own[0]);
    assert!(!has_flying(&engine, returned));
    assert!(has_flying(&engine, own[1]));
    driver.finish_turn(&mut engine);
    assert!(!has_flying(&engine, own[1]));
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    driver.pass_window(&mut engine);
    if let Some(pending) = engine.pending_trigger_order_decision() {
        let command = pending.choose(pending.candidates.clone()).unwrap();
        driver.commit(&mut engine, pending.player, command);
    }
    for _ in 0..2 {
        driver.resolve(&mut engine);
    }
    assert!(has_flying(&engine, returned));
    assert!(has_flying(&engine, own[1]));
}
