//! Resume the controller's choice of a subset of the previously targeted creatures.

use vizier_core::ObjectId;

use super::{Step, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, ObjectRole, PhaseOutSubsetInstruction, ProgramEvaluation,
};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.requests.front())
        .is_some_and(|request| matches!(request, EvaluationRequest::PhaseOutSubset(_)))
}

pub(in crate::game) fn stage_matches(engine: &MagicEngine, in_flight: &InFlightAction) -> bool {
    in_flight
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
        .is_some_and(|request| match request {
            EvaluationRequest::PhaseOutSubset(request) => {
                validate(engine, in_flight, request).is_ok()
            }
            _ => false,
        })
}

fn choice(
    view: &MagicEngine,
    request: &PhaseOutSubsetInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    if !view.active_game().players.contains_key(&request.player)
        || request.candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || request
            .candidates
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != request.candidates.len()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let candidates = request.candidates.iter().copied().filter(|id| {
        matches!(view.state.objects().get(*id).map(|object| &object.role), Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
    }).collect::<Vec<_>>();
    let maximum =
        u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightCursor)?;
    Ok(ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::PhaseOutSubset,
        minimum: 0,
        maximum,
        ordered: false,
        candidates,
    })
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &PhaseOutSubsetInstruction,
) -> Result<(), EngineFault> {
    let expected = choice(engine, request)?;
    if cursor.decision_player != request.player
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
    request: &PhaseOutSubsetInstruction,
) -> Result<Step, EngineFault> {
    let choice = choice(view, request)?;
    let decision = if choice.candidates.is_empty() {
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
        stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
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
    let Some(EvaluationRequest::PhaseOutSubset(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let expected = choice(engine, request)?;
    if selected.iter().any(|id| !expected.candidates.contains(id)) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut plan = super::resolution_prefix(
        engine,
        engine
            .in_flight
            .as_ref()
            .ok_or(EngineFault::InvalidInFlightCursor)?
            .subject
            .object(),
    );
    plan.after
        .extend(super::super::phasing::phase_out_until_next_turn_mutations(
            engine,
            selected,
            request.player,
        )?);
    evaluation.requests.pop_front();
    Ok(plan)
}
