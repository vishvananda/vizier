use super::*;
use crate::game::{
    MagicOutcome,
    test_support::{self, Driver},
};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, ObjectId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000a501";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn board(ascend: bool, others: usize) -> (crate::game::MagicEngine, Driver, Vec<ObjectId>) {
    let text = if ascend {
        "Ascend\nThis creature gets +2/+2 as long as you have the city's blessing."
    } else {
        "This creature gets +2/+2 as long as you have the city's blessing."
    };
    let subject = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Ascender", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"3", "toughness":"3", "oracle_text":text}).to_string();
    let cards = format!("{}\n{subject}", test_support::CARDS);
    let mut first = vec![SUBJECT];
    first.extend(std::iter::repeat_n(test_support::BEARS, others - 2));
    let (engine, _, driver, objects, _) =
        test_support::setup_battlefield(MatchId([165; 16]), &cards, &first, &[test_support::BEARS]);
    (engine, driver, objects)
}

pub(crate) fn threshold_is_controlled_permanents_and_blessing_survives_departures_and_checkpoint() {
    assert_eq!(
        CITYS_BLESSING_DESIGNATION,
        crate::state::DesignationKindId(16)
    );
    for existing in [
        crate::state::CLASS_LEVEL_DESIGNATION,
        crate::state::EXERTED_DESIGNATION,
        crate::state::MONSTROUS_DESIGNATION,
    ] {
        assert_ne!(CITYS_BLESSING_DESIGNATION, existing);
    }

    for (ascend, others, blessed) in [
        (true, 8, false),
        (true, 9, true),
        (true, 10, true),
        (false, 9, false),
    ] {
        let (mut engine, mut driver, objects) = board(ascend, others);
        driver.enter_main(&mut engine);
        assert_eq!(
            crate::state::citys_blessing::has_blessing(&engine.state, engine.state.root_game, A),
            blessed
        );
        assert!(!crate::state::citys_blessing::has_blessing(
            &engine.state,
            engine.state.root_game,
            B
        ));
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
        if blessed {
            test_support::move_to_zone(
                &mut engine,
                objects[0],
                ZoneKind::Graveyard,
                Some(A),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
            assert!(crate::state::citys_blessing::has_blessing(
                &engine.state,
                engine.state.root_game,
                A
            ));
            driver.checkpoint(&engine);
            driver.pass_holder(&mut engine);
            driver.pass_holder(&mut engine);
            assert!(crate::state::citys_blessing::has_blessing(
                &engine.state,
                engine.state.root_game,
                A
            ));
        }
    }
}

pub(crate) fn spell_ascend_grants_once_without_a_permanent_keyword() {
    let (mut engine, mut driver, _) = board(false, 9);
    driver.enter_main(&mut engine);
    let mutation = spell_mutation(&engine.state, &engine.pack, &engine.characteristic_rules, A)
        .unwrap()
        .unwrap();
    let holder = engine.priority_starter();
    let meta = driver.meta(&engine, holder);
    let outcome =
        engine.commit_with_state_based(meta, RulesSource::Rule(RULE), vec![mutation], holder);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(crate::state::citys_blessing::has_blessing(
        &engine.state,
        engine.state.root_game,
        A
    ));
    assert!(
        spell_mutation(&engine.state, &engine.pack, &engine.characteristic_rules, A)
            .unwrap()
            .is_none()
    );
    let (mut engine, mut driver, _) = board(false, 8);
    driver.enter_main(&mut engine);
    assert!(
        spell_mutation(&engine.state, &engine.pack, &engine.characteristic_rules, A)
            .unwrap()
            .is_none()
    );
}

#[test]
fn citys_blessing_public_roots_keep_the_player_fact_and_reject_forgery() {
    let (mut engine, mut driver, _) = board(true, 9);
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
        assert!(crate::state::citys_blessing::has_blessing(
            &root.state,
            root.state.root_game,
            A
        ));
        assert!(!crate::state::citys_blessing::has_blessing(
            &root.state,
            root.state.root_game,
            B
        ));
        for forgery in 0..4 {
            let mut forged = graph.clone();
            let record = forged
                .players
                .iter_mut()
                .find(|player| player.id == A)
                .unwrap()
                .designations
                .iter_mut()
                .find(|record| record.kind == CITYS_BLESSING_DESIGNATION)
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
