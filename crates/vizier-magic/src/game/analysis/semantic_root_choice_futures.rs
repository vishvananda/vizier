//! Shared complete-checkpoint and independent-root proof for every typed answer.
use super::truth;
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::{
    AnalysisHandle, HypotheticalPosition, MagicEngine, MagicOutcome, SemanticDecisionAnswer,
    SimulationTransition, ViewerProjection,
};
use std::collections::BTreeMap;
use vizier_core::{MatchId, ObjectId, PlayerId};

fn answer_checkpoint(
    mut engine: MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    answer: &SemanticDecisionAnswer,
    viewer: PlayerId,
) -> MagicEngine {
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(&engine);
    let context = Context::from_engine(&engine, bindings, viewer).unwrap();
    let command = crate::game::analysis::semantic_choices::command(&context, answer).unwrap();
    let outcome = driver.submit(&mut engine, viewer, command, String::new());
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedPayment(_)
        ),
        "{outcome:?}"
    );
    driver.checkpoint(&engine);
    engine
}

pub(super) fn every_answer(
    engine: &MagicEngine,
    viewer: PlayerId,
    expected: usize,
) -> Vec<MagicEngine> {
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = super::try_projected_view_with_projection(engine, viewer, &mut projection).unwrap();
    let graph = view.recipient().graph();
    let native_bindings = engine
        .state
        .objects()
        .iter()
        .filter_map(|(object, _)| {
            projection
                .issued_handle(object)
                .map(|handle| (AnalysisHandle(handle), object))
        })
        .collect::<BTreeMap<_, _>>();
    let mut hypothesis = truth(engine, graph);
    if crate::game::entry_exile::is_pending(engine) && graph.pending_variables.is_some() {
        // The entry receipt distinguishes physical copies. The generic test
        // hypothesis matches card names and may pick a copy left in the graveyard.
        let actual = engine
            .recipient_audit_successors(&projection, &view)
            .expect("entry-exile audit witness");
        hypothesis.successors = actual.successors;
        hypothesis.successor_chains = actual.successor_chains;
        hypothesis.indirect_successors = actual.indirect_successors;
        hypothesis.hidden_successors = actual.hidden_successors;
        hypothesis.retired_successors = actual.retired_successors;
    }
    let (root, root_bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([254; 16]),
        [254; 32],
        engine.pack.clone(),
        graph,
        &hypothesis,
    )
    .unwrap_or_else(|error| {
        panic!(
            "independent typed choice root: {error:?}; stage {:?}",
            engine.in_flight.as_ref().map(|cursor| &cursor.stage)
        )
    });
    let (context, _) = Context::semantic_seed(&root, &root_bindings, viewer).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    let native = HypotheticalPosition::new(engine.clone(), 7, native_bindings.clone());
    let rebuilt = HypotheticalPosition::new(root.clone(), 9, root_bindings.clone());
    let answers = native.pending_answers(32).unwrap();
    assert!(answers.complete);
    assert_eq!(
        answers.choices.len(),
        expected,
        "{answers:?}; stage {:?}",
        engine.in_flight.as_ref().unwrap().stage
    );
    assert_eq!(rebuilt.pending_answers(32).unwrap(), answers);
    answers
        .choices
        .iter()
        .map(|answer| {
            let SimulationTransition::Complete {
                position: first, ..
            } = native.fork_after_answer(answer, 100_000).unwrap()
            else {
                panic!("native answer")
            };
            let SimulationTransition::Complete {
                position: second, ..
            } = rebuilt.fork_after_answer(answer, 100_000).unwrap()
            else {
                panic!("reconstructed answer")
            };
            assert_eq!(
                first.engine.semantic_reference_graph(viewer).unwrap(),
                second.engine.semantic_reference_graph(viewer).unwrap()
            );
            let first = answer_checkpoint(engine.clone(), &native_bindings, answer, viewer);
            let second = answer_checkpoint(root.clone(), &root_bindings, answer, viewer);
            assert_eq!(
                first.semantic_reference_graph(viewer).unwrap(),
                second.semantic_reference_graph(viewer).unwrap()
            );
            first
        })
        .collect()
}
