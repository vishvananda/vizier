//! The conniving creature survives the draw and discard decision in the typed
//! request queue. This continuation applies counters after the discard move.

use vizier_core::ObjectId;

use super::{Step, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::InFlightAction;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, ConniveCounterInstruction, EvaluationRequest, ObjectReference,
    PerformedKeywordAction, ProgramEvaluation,
};

fn nonland_count(view: &MagicEngine, cards: &[ObjectId]) -> i64 {
    i64::try_from(
        cards
            .iter()
            .filter(|card| {
                view.card_definition(**card)
                    .is_some_and(|definition| !view.pack.is_land(definition))
            })
            .count(),
    )
    .unwrap_or(i64::MAX)
}

fn counter_request(
    view: &MagicEngine,
    creature: ObjectId,
    cards: &[ObjectId],
) -> Option<EvaluationRequest> {
    // The last step also records that the creature connived, which only a
    // watcher of acts reads.
    let count = nonland_count(view, cards);
    (count > 0 || view.pack.watches_object_acts()).then_some(EvaluationRequest::ConniveCounter(
        ConniveCounterInstruction { creature, count },
    ))
}

pub(super) fn schedule_counter(
    view: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    cards: &[ObjectId],
) {
    let Some(EvaluationRequest::ConniveDiscard(request)) = evaluation.requests.front() else {
        return;
    };
    if let Some(counter) = counter_request(view, request.creature, cards) {
        evaluation.requests.insert(1, counter);
    }
}

pub(super) fn schedule_counter_after_pop(
    view: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    cards: &[ObjectId],
    cursor: &InFlightAction,
) {
    let Some(EvaluationRequest::ConniveDiscard(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|old| old.requests.front())
    else {
        return;
    };
    if let Some(counter) = counter_request(view, request.creature, cards) {
        evaluation.requests.push_front(counter);
    }
}

pub(super) fn validate_counter(request: ConniveCounterInstruction) -> Result<(), EngineFault> {
    if request.count < 0 || request.count > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn counter_step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: ConniveCounterInstruction,
) -> Result<Step, EngineFault> {
    validate_counter(request)?;
    let mut plan = BoundaryPlan::default();
    if request.count > 0 {
        crate::game::source_counter::change(
            view.rules_query(),
            &ObjectReference::Live(request.creature),
            vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
            request.count,
            &mut plan.after,
        )?;
    }
    if view.pack.watches_object_acts() {
        plan.after
            .extend(crate::game::object_act_triggers::performed(
                view,
                PerformedKeywordAction::Connive,
                request.creature,
            ));
    }
    evaluation.requests.pop_front();
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}
