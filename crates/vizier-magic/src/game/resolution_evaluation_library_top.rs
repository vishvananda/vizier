//! Ordered hand-to-library requests after the shared draw procedure.

use vizier_core::{ObjectId, PlayerId};

use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, LibraryTopChoiceInstruction, ProgramEvaluation, TargetRef,
    ZoneKind,
};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().and_then(instruction).is_some()
}

fn instruction(cursor: &InFlightAction) -> Option<LibraryTopChoiceInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::LibraryTopChoice(request) => Some(*request),
        _ => None,
    }
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    let request = instruction(cursor)?;
    Some((request.player, choice(engine, object, request).ok()?))
}

fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: LibraryTopChoiceInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    if request.count <= 0 || !engine.active_game().players.contains_key(&request.player) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(request.player)))
        .to_vec();
    candidates.sort_unstable();
    let required = usize::try_from(request.count)
        .unwrap_or(usize::MAX)
        .min(candidates.len());
    let required = u32::try_from(required).map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::CleanupDiscard,
        minimum: required,
        maximum: required,
        ordered: true,
        candidates,
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: LibraryTopChoiceInstruction,
) -> Result<(), EngineFault> {
    let expected = choice(engine, cursor.subject.object(), request)?;
    if cursor.decision_player != request.player
        || expected.minimum == 0
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: LibraryTopChoiceInstruction,
) -> Result<super::Step, EngineFault> {
    let choice = choice(view, object, request)?;
    let decision = if choice.minimum == 0 {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(super::Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::LibraryTopChoice(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let destination = engine.location(ZoneKind::Library, Some(request.player));
    // A region appends at its top. Reverse the player's top-to-bottom answer.
    let requests = selected
        .iter()
        .rev()
        .map(|object| {
            crate::game::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(*object),
                destination,
                request.player,
            )
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .map(|movement| {
            movement.with_library_placement(crate::state::LibraryPlacementEvidence {
                edge: crate::state::LibraryEdge::Top,
                order: crate::state::LibraryPlacementOrder::ChosenBy(request.player),
            })
        })
        .collect::<Vec<_>>();
    evaluation.requests.pop_front();
    Ok(BoundaryPlan {
        zone_change_batches: (!requests.is_empty())
            .then_some(requests)
            .into_iter()
            .collect(),
        ..BoundaryPlan::default()
    })
}
