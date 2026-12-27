//! The resolutions that wait while an event body runs inside them, in the
//! references of a viewer's graph.
//!
//! A frame carries the waiting evaluation itself. Each object that it holds is
//! a position in the frame's list of references, so the list is all that a
//! root has to bind again.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::{SemanticObjectReference, SimulationError};
use crate::SemanticTimestamp;
use crate::state::{
    CallerFrame, MAXIMUM_CALLER_FRAMES, ObjectReference, ProgramEvaluation, Timestamp,
};

/// One waiting resolution. The nearest caller of the body is first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCallerFrame {
    pub object: SemanticObjectReference,
    pub since: Option<SemanticTimestamp>,
    pub draw_floor: Option<u32>,
    pub illegal_slots: Vec<u32>,
    /// The waiting evaluation. An object in it has the slot of its position in
    /// `objects` and generation one.
    pub evaluation: Box<ProgramEvaluation>,
    pub objects: Vec<SemanticObjectReference>,
}

/// Name the objects of each waiting resolution. A resolution that holds an
/// object that the viewer may not name is not exported.
pub(super) fn export(
    waiting: Option<&CallerFrame>,
    closure: &mut super::Closure<'_>,
    history: &mut super::super::semantic_history::History,
) -> Result<Vec<SemanticCallerFrame>, SimulationError> {
    let mut frames = Vec::new();
    let mut next = waiting;
    while let Some(frame) = next {
        if frames.len() >= MAXIMUM_CALLER_FRAMES
            || !frame.evaluation.requests.is_empty()
            || !frame.evaluation.entry_copy_answers.is_empty()
            || frame.evaluation.completed_vote.is_some()
        {
            return Err(SimulationError::InvalidObservation);
        }
        let mut evaluation = frame.evaluation.clone();
        evaluation.caller = None;
        next = frame.evaluation.caller.as_deref();
        let mut objects = Vec::new();
        evaluation.try_map_held_objects(
            |held| {
                let named = closure.reference(held)?;
                let position = objects
                    .iter()
                    .position(|candidate| *candidate == named)
                    .unwrap_or_else(|| {
                        objects.push(named);
                        objects.len() - 1
                    });
                let slot = u32::try_from(position).map_err(|_| SimulationError::WorkBudget)?;
                *held = ObjectReference::Live(ObjectId::from_parts(slot, 1));
                Ok(())
            },
            |_| Err(SimulationError::InvalidObservation),
        )?;
        frames.push(SemanticCallerFrame {
            object: closure.reference(&ObjectReference::Live(frame.object))?,
            since: frame
                .since
                .map(|time| history.timestamp(time))
                .transpose()?,
            draw_floor: frame.draw_floor,
            illegal_slots: frame.illegal_slots.clone(),
            evaluation: Box::new(evaluation),
            objects,
        });
    }
    Ok(frames)
}

/// The waiting resolutions of a root, with the objects that `object` binds.
pub(super) fn import(
    engine: &crate::MagicEngine,
    frames: &[SemanticCallerFrame],
    since: Vec<Option<Timestamp>>,
    mut object: impl FnMut(SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
) -> Result<Option<Box<CallerFrame>>, SimulationError> {
    if frames.len() > MAXIMUM_CALLER_FRAMES || since.len() != frames.len() {
        return Err(SimulationError::InvalidObservation);
    }
    // A target that left, such as a creature that explores after it left.
    let recorded = |departed| {
        engine
            .rules_query()
            .last_known(departed)
            .map(|snapshot| snapshot.object.id)
            .ok_or(SimulationError::InvalidObservation)
    };
    let mut waiting = None;
    for (frame, since) in frames.iter().zip(since).rev() {
        let mut evaluation = frame.evaluation.as_ref().clone();
        evaluation.try_map_held_objects(
            |held| {
                let ObjectReference::Live(slot) = held else {
                    return Err(SimulationError::InvalidObservation);
                };
                let named = usize::try_from(slot.slot)
                    .ok()
                    .and_then(|position| frame.objects.get(position))
                    .ok_or(SimulationError::InvalidObservation)?;
                *held = object(*named)?;
                Ok(())
            },
            recorded,
        )?;
        evaluation.caller = waiting;
        let ObjectReference::Live(resolving) = object(frame.object)? else {
            return Err(SimulationError::InvalidObservation);
        };
        waiting = Some(Box::new(CallerFrame {
            object: resolving,
            since,
            draw_floor: frame.draw_floor,
            illegal_slots: frame.illegal_slots.clone(),
            evaluation,
        }));
    }
    Ok(waiting)
}
