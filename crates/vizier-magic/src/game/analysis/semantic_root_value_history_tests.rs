//! Public historical queries must feed the real continuation, not today's state.

use super::value_choices::{consultation_with_prefix, life_before_and_between_choices};
use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::{
    HypotheticalPosition, MagicEngine, SemanticReferenceGraph, SimulationError,
    SimulationTransition,
};
use std::collections::BTreeMap;
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

fn historical_life_program(program: &mut vizier_rules::Program) {
    life_before_and_between_choices(program);
    program.required_capabilities.insert(Capability::StateQuery);
    let player = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::Choose { player, .. } = operation {
                Some(*player)
            } else {
                None
            }
        })
        .unwrap();
    for (amount, output) in [(513, 516), (514, 517)] {
        let index = program.operations.iter().position(|operation| {
            matches!(operation, Operation::ConstInt { out, .. } if out.index == amount)
        }).unwrap();
        program.operations.insert(
            index,
            Operation::Query {
                out: Register::new(output, ValueType::Int),
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
        );
    }
    let suffix = program
        .operations
        .iter_mut()
        .find(|operation| matches!(operation, Operation::ConstInt { out, .. } if out.index == 515))
        .unwrap();
    *suffix = Operation::CheckedAdd {
        out: Register::new(515, ValueType::Int),
        left: Register::new(516, ValueType::Int),
        right: Register::new(517, ValueType::Int),
    };
}

fn rejected(engine: &MagicEngine, graph: &SemanticReferenceGraph) {
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([157; 16]),
            [158; 32],
            engine.card_pack().clone(),
            graph,
            &truth(engine, graph),
        ),
        Err(SimulationError::InvalidObservation)
    ));
}

#[test]
fn historical_queries_before_and_between_choices_rebuild_and_feed_future_arithmetic() {
    let engine = consultation_with_prefix(true, historical_life_program);
    let viewer = PlayerId(1);
    let view = projected_view(&engine, viewer);
    let graph = view.recipient().graph();
    let queries = &graph
        .pending_value_choice
        .as_ref()
        .unwrap()
        .historical_queries;
    assert_eq!(
        queries.iter().map(|query| query.value).collect::<Vec<_>>(),
        vec![20, 23]
    );
    assert_eq!(engine.project(viewer).players[0].life, 28);
    let opponent = engine.semantic_reference_graph(PlayerId(2)).unwrap();
    assert!(opponent.pending && opponent.pending_value_choice.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([159; 16]),
        [160; 32],
        engine.card_pack().clone(),
        graph,
        &truth(&engine, graph),
    )
    .expect("historical scalar root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    assert_eq!(
        root.project(viewer).players[0].life,
        28,
        "no duplicate prior effects"
    );
    let original = HypotheticalPosition::new(engine.clone(), 1, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    let answers = original.pending_answers(16).unwrap();
    assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
    let answer = answers.choices.first().unwrap();
    for position in [original, rebuilt] {
        let SimulationTransition::Complete { position, .. } =
            position.fork_after_answer(answer, 1_000_000).unwrap()
        else {
            panic!("complete historical continuation")
        };
        assert_eq!(
            position.engine().project(viewer).players[0].life,
            71,
            "28 + historical 20 + historical 23, rather than current 28 twice"
        );
    }
    for mutation in 0..7 {
        let mut changed = graph.clone();
        let observations = &mut changed
            .pending_value_choice
            .as_mut()
            .unwrap()
            .historical_queries;
        match mutation {
            0 => observations[0].instruction = u32::MAX,
            1 => observations[0].player = PlayerId(2),
            2 => observations[0].value = 28, // redundant current answer
            3 => observations.push(observations[0]),
            4 => observations.reverse(),
            5 => observations[0].instruction += 1, // constant, not query
            6 => observations[0].player = PlayerId(99),
            _ => unreachable!(),
        }
        rejected(&engine, &changed);
    }
}

#[test]
fn privately_derived_player_query_cannot_export_a_historical_observation() {
    let engine =
        consultation_with_prefix(true, |program| {
            historical_life_program(program);
            let index = program.operations.iter().position(|operation| {
            matches!(operation, Operation::Query { out, .. } if out.index == 516)
        }).unwrap();
            let Operation::Query { inputs, .. } = &program.operations[index] else {
                unreachable!()
            };
            let controller = inputs[0];
            // Even this public derivation needs an operand-disclosure policy before
            // it can qualify. Do not admit arbitrary derived Player registers.
            let other = Register::new(519, ValueType::Player);
            let derived = Register::new(520, ValueType::Player);
            program.operations.splice(
                index..index,
                [
                    Operation::Query {
                        out: other,
                        kind: QueryKind::OpponentOfPlayer,
                        inputs: vec![controller],
                    },
                    Operation::Query {
                        out: derived,
                        kind: QueryKind::OpponentOfPlayer,
                        inputs: vec![other],
                    },
                ],
            );
            let Operation::Query { inputs, .. } = &mut program.operations[index + 2] else {
                unreachable!()
            };
            inputs[0] = derived;
        });
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    assert!(graph.pending && graph.pending_value_choice.is_none());
}

#[test]
fn historical_query_values_recover_from_public_events_without_the_retained_evaluation() {
    let engine = consultation_with_prefix(true, historical_life_program);
    let mut graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let expected = std::mem::take(
        &mut graph
            .pending_value_choice
            .as_mut()
            .unwrap()
            .historical_queries,
    );
    let mut record = engine.serialization_record();
    record.in_flight = None;
    // Select the pinned program through the public resolving spell instead of
    // depending on its private cursor/register table for recovery.
    let definition = engine
        .card_pack()
        .id_for_name("Generic Consultation")
        .unwrap();
    let program_id = engine.card_pack().abilities(definition)[0]
        .primary_program()
        .unwrap();
    let program = engine.pack.verified_program(program_id).unwrap().0;
    let instructions = program
        .operations
        .iter()
        .enumerate()
        .filter_map(|(index, operation)| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::PlayerLifeTotal,
                    ..
                }
            )
            .then_some(u32::try_from(index).unwrap())
        })
        .collect::<Vec<_>>();
    let life_events = record
        .batches
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let crate::state::MagicEventKind::LifeChanged {
                player,
                before,
                after,
                ..
            } = event.kind
            {
                assert_eq!(event.visibility, crate::state::VisibilityScope::Public);
                Some((player, before.get(), after.get()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        life_events,
        vec![(PlayerId(1), 20, 23), (PlayerId(1), 23, 28)]
    );
    assert_eq!(instructions.len(), life_events.len());
    // This fixture pins each query immediately before its corresponding life
    // effect. A general recipient stream must carry that evaluation timing;
    // public life events alone cannot infer it for arbitrary programs.
    let recovered = instructions
        .into_iter()
        .zip(life_events)
        .map(
            |(instruction, (player, value, _))| crate::SemanticScalarQueryObservation {
                instruction,
                player,
                value,
            },
        )
        .collect::<Vec<_>>();
    assert_eq!(
        recovered, expected,
        "primitive events, not an exported query summary"
    );
    graph
        .pending_value_choice
        .as_mut()
        .unwrap()
        .historical_queries = recovered;
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([161; 16]),
        [162; 32],
        engine.card_pack().clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .unwrap();
    let retained = HypotheticalPosition::new(engine, 1, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 2, bindings);
    let answer = &retained.pending_answers(16).unwrap().choices[0];
    let SimulationTransition::Complete { position, .. } =
        rebuilt.fork_after_answer(answer, 1_000_000).unwrap()
    else {
        panic!("resume from recovered history")
    };
    assert_eq!(position.engine().project(PlayerId(1)).players[0].life, 71);
}
