//! Recipient-local action issuance for the optional reveal selection.
use super::*;
use crate::game::test_support::{Driver, node_fixture_pack, object_in};
use crate::state::DecisionValue;
use crate::{PuzzleCard, PuzzleSetup, SemanticDecisionKind};

const ASSASSIN: &str = "370c5e5f-709b-415b-9b65-3f224d6ef1c7";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/printed_recipient_roots/nightshade_assassin_sources.jsonl"
));

#[test]
fn printed_assassin_issued_semantic_hand_answers_rebind_to_independent_root() {
    let pack = node_fixture_pack(SOURCE);
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut rows = vec![
        (ASSASSIN, a, ZoneKind::Hand, 0),
        (ASSASSIN, a, ZoneKind::Hand, 0),
        (ASSASSIN, a, ZoneKind::Hand, 0),
        (FOREST, a, ZoneKind::Hand, 0),
        (BEARS, b, ZoneKind::Battlefield, 3),
        (SWAMP, a, ZoneKind::Library, 0),
        (SWAMP, b, ZoneKind::Library, 0),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, a, ZoneKind::Battlefield, 0), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([119; 16]),
        [119; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..4 {
        let activation = *engine.available_mana_abilities(a).first().unwrap();
        driver.commit(
            &mut engine,
            a,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, ASSASSIN);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    for _ in 0..8 {
        if engine.pending_target_decision().is_some() {
            break;
        }
        let result = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{result:?}"
        );
    }
    let decision = engine.pending_target_decision().unwrap();
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.commit(
        &mut engine,
        a,
        decision.choose_single(Target::Object(bear)).unwrap(),
    );
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        let result = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{result:?}"
        );
    }
    let offer = engine.pending_value_decision().unwrap();
    driver.next_command = engine.pending_command_id().unwrap().0;
    let result = driver.submit(
        &mut engine,
        a,
        MagicCommand::ChooseValue {
            decision_id: offer.id,
            decision_revision: offer.expected_revision,
            value: DecisionValue::Bool(true),
        },
        String::new(),
    );
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "{result:?}"
    );
    let graph = engine.semantic_reference_graph(a).unwrap();
    let (rebuilt, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([120; 16]),
        [120; 32],
        engine.card_pack().clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent chooser root");
    let native = HypotheticalPosition::new(engine, 98, BTreeMap::new());
    let root = HypotheticalPosition::new(rebuilt, 99, bindings);
    let offered = native.pending_answers(32).expect("native issued answers");
    let replayed = root.pending_answers(32).expect("root issued answers");
    assert_eq!(replayed, offered);
    assert!(replayed.choices.iter().any(|answer| matches!(&answer.kind,
        SemanticDecisionKind::Objects { objects, .. } if objects.is_empty())));
    let answer = replayed
        .choices
        .iter()
        .find(|answer| {
            matches!(&answer.kind,
        SemanticDecisionKind::Objects { objects, .. } if objects.len() == 1)
        })
        .unwrap();
    let SimulationTransition::Complete { position, .. } = root
        .fork_after_answer(answer, 100_000)
        .expect("issued answer")
    else {
        panic!("selection did not finish")
    };
    let bear = object_in(&position.engine, None, ZoneKind::Battlefield, BEARS);
    assert_eq!(
        position
            .engine
            .current_characteristics(bear)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
}
