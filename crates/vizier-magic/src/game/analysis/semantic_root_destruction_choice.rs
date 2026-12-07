//! Bind a public destruction choice to its independently recovered input cursor.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::ProgramEvaluation;
use crate::{AnalysisHandle, MagicEngine, SemanticPendingObjectChoice, SimulationError};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn attach(
    engine: &MagicEngine,
    cursor: &mut InFlightAction,
    object: ObjectId,
    choice: &SemanticPendingObjectChoice,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    evaluation: ProgramEvaluation,
) -> Result<(), SimulationError> {
    let bind = |handles: &[AnalysisHandle]| {
        handles
            .iter()
            .map(|handle| {
                bindings
                    .get(handle)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let chosen = bind(&choice.chosen)?;
    let (chooser, candidates) = crate::game::resolution_evaluation::destruction::choice_at_input(
        engine,
        object,
        &evaluation,
        &chosen,
    )
    .ok_or(SimulationError::InvalidObservation)?;
    let presented = bind(&choice.candidates)?;
    let mut received = presented.clone();
    let mut expected = candidates.clone();
    received.sort_unstable();
    expected.sort_unstable();
    if chooser != choice.decision_player || received != expected {
        return Err(SimulationError::InvalidObservation);
    }
    cursor.subject = InFlightSubject::ResolutionAbility(object);
    cursor.stage = InFlightStage::ObjectChoice {
        candidates: presented,
        chosen,
    };
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    Ok(())
}
