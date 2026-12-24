use super::*;
use crate::game::test_support::{self, Driver};
use crate::state::{ObjectRole, RuleTag, ZoneKind, enduring_story::has_story};
use vizier_core::{MatchId, ObjectId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000a195";
const PROPS: [&str; 3] = [
    "00000000-0000-4000-8000-00000000a196",
    "00000000-0000-4000-8000-00000000a197",
    "00000000-0000-4000-8000-00000000a198",
];
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn board(
    keyword: bool,
    kind: &str,
    count: usize,
) -> (
    super::super::MagicEngine,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    let text = format!(
        "{}This creature gets +1/+0 as long as you have an enduring story.",
        if keyword { "Storied\n" } else { "" }
    );
    let subject = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Storykeeper", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"3", "toughness":"3", "oracle_text":text}).to_string();
    let prop = PROPS.iter().enumerate().map(|(i, oracle)| serde_json::json!({"oracle_id":oracle, "name":format!("Generic Story Permanent {i}"), "layout":"normal", "mana_cost":"{0}", "type_line":kind, "power":"1", "toughness":"3", "oracle_text":if kind.contains("Saga") {"I — You gain 1 life."} else {"{T}: Add {C}."}}).to_string()).collect::<Vec<_>>().join("\n");
    let cards = format!("{}\n{subject}\n{prop}", test_support::CARDS);
    let mut first = vec![SUBJECT];
    first.extend(PROPS.iter().copied().take(count));
    let (engine, _, driver, objects, second) =
        test_support::setup_battlefield(MatchId([195; 16]), &cards, &first, &[PROPS[2]]);
    (engine, driver, objects, second)
}

pub(crate) fn counts_distinct_qualifiers_requires_keyword_and_keeps_story_after_departures() {
    for (keyword, kind, count, expected) in [
        (true, "Artifact", 3, true),
        (true, "Legendary Land", 3, true),
        (true, "Legendary Artifact Enchantment — Saga", 2, false),
        (true, "Creature", 3, false),
        (false, "Artifact", 3, false),
    ] {
        let (mut engine, mut driver, objects, _) = board(keyword, kind, count);
        driver.enter_main(&mut engine);
        assert_eq!(
            has_story(&engine.state, engine.state.root_game, A),
            expected,
            "{kind}"
        );
        assert!(!has_story(&engine.state, engine.state.root_game, B));
        assert_eq!(
            engine
                .current_characteristics(objects[0])
                .unwrap()
                .power
                .unwrap()
                .get(),
            if expected { 4 } else { 3 }
        );
        assert!(
            permanent_mutations(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                false
            )
            .unwrap()
            .is_empty()
        );
        if expected {
            for object in &objects {
                test_support::move_to_zone(
                    &mut engine,
                    *object,
                    ZoneKind::Graveyard,
                    Some(A),
                    ObjectRole::ZoneCard,
                    driver.next_command,
                );
                driver.next_command += 1;
            }
            driver.checkpoint(&engine);
            assert!(has_story(&engine.state, engine.state.root_game, A));
        }
    }
}

pub(crate) fn counts_current_control_and_ignores_phased_out_permanents() {
    for phased in [true, false] {
        let (mut engine, _, _, second) = board(true, "Artifact", 2);
        assert!(!has_story(&engine.state, engine.state.root_game, A));
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(second[0]).unwrap().role
        else {
            panic!("permanent")
        };
        if phased {
            permanent.base_controller = A;
            permanent.phased_out = true;
        }
        assert!(
            permanent_mutations(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                false
            )
            .unwrap()
            .is_empty()
        );
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(second[0]).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = A;
        permanent.phased_out = false;
        assert_eq!(
            permanent_mutations(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                false
            )
            .unwrap()
            .len(),
            1
        );
    }
}

pub(crate) fn story_public_roots_keep_player_fact_and_reject_forgery() {
    let (mut engine, mut driver, _, _) = board(true, "Artifact", 3);
    driver.enter_main(&mut engine);
    for viewer in [A, B] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut hypothesis = crate::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..crate::SemanticRootHypothesis::default()
        };
        for player in [A, B] {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, hand);
        }
        let root = crate::MagicEngine::from_semantic_graph(
            MatchId([166; 16]),
            [166; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert!(has_story(&root.state, root.state.root_game, A));
        assert!(!has_story(&root.state, root.state.root_game, B));
        for forgery in 0..4 {
            let mut forged = graph.clone();
            let record = forged
                .players
                .iter_mut()
                .find(|player| player.id == A)
                .unwrap()
                .designations
                .iter_mut()
                .find(|record| record.kind == DESIGNATION)
                .unwrap();
            match forgery {
                0 => record.value = TypedValue::Bool(false),
                1 => record.slot = 1,
                2 => record.duration = Duration::Uses(1.into()),
                3 => record.source = crate::SemanticCostSource::Rule(RuleTag(1)),
                _ => unreachable!(),
            }
            assert!(
                crate::MagicEngine::from_semantic_graph(
                    MatchId([166; 16]),
                    [166; 32],
                    engine.pack.clone(),
                    &forged,
                    &hypothesis,
                )
                .is_err()
            );
        }
    }
}
