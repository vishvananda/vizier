//! Project and rebind the uncommitted public payment choices for their answerer.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_core::ObjectId;

use crate::game::analysis::simulation_actions::Context;
use crate::{
    AnalysisHandle, BatchOptionalPaymentAnswer, BatchPaymentElection, MagicEngine,
    SemanticReferenceGraph, SimulationError,
};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Vec<BatchOptionalPaymentAnswer<AnalysisHandle>>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref().filter(|cursor| {
        engine.decision_authority(cursor.decision_player) == Some(context.view.viewer)
    }) else {
        return Ok(Vec::new());
    };
    convert(&cursor.batch_optional_payment_answers, |object| {
        context.bound_object(object)
    })
}

pub(super) fn bind(
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<Vec<BatchOptionalPaymentAnswer<ObjectId>>, SimulationError> {
    convert(&graph.pending_batch_optional_payment_answers, |handle| {
        if !graph.battlefield.iter().any(|row| row.handle == handle) {
            return Err(SimulationError::InvalidObservation);
        }
        bindings
            .get(&handle)
            .copied()
            .ok_or(SimulationError::InvalidObservation)
    })
}

fn convert<A: Copy, B>(
    answers: &[BatchOptionalPaymentAnswer<A>],
    bind: impl Fn(A) -> Result<B, SimulationError>,
) -> Result<Vec<BatchOptionalPaymentAnswer<B>>, SimulationError> {
    answers
        .iter()
        .map(|answer| {
            Ok(BatchOptionalPaymentAnswer {
                player: answer.player,
                election: match &answer.election {
                    BatchPaymentElection::Decline => BatchPaymentElection::Decline,
                    BatchPaymentElection::Damage => BatchPaymentElection::Damage,
                    BatchPaymentElection::Sacrifice(objects) => BatchPaymentElection::Sacrifice(
                        objects
                            .iter()
                            .copied()
                            .map(&bind)
                            .collect::<Result<_, _>>()?,
                    ),
                },
            })
        })
        .collect()
}
