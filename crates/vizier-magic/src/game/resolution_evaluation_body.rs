//! Run an event body inside the resolution that caused its event, directly
//! after that event (rule 615.5). The resolution waits in the body's
//! evaluation and goes on at its next instruction when the body has resolved.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;
use vizier_rules::Operation;

use super::{context, modal};
use crate::game::command::InitialPlan;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CallerFrame, CauseRef, CommittedEvent, MAXIMUM_CALLER_FRAMES, MagicEventKind, MagicState,
    ObjectReference, ProgramEvaluation, RulesSource,
};

/// The state after the resolution went into a body or came back from one.
pub(super) struct Switched {
    pub(super) state: MagicState,
    pub(super) initial: InitialPlan,
    pub(super) events: Vec<CommittedEvent>,
    pub(super) object: ObjectId,
}

/// Preview `mutations` on the engine's staged state.
fn preview(
    view: &MagicEngine,
    state: &MagicState,
    object: ObjectId,
    cause: CauseRef,
    mutations: Vec<MagicEventKind>,
) -> Result<(MagicState, InitialPlan, Vec<CommittedEvent>), EngineFault> {
    let initial = InitialPlan {
        mutations: vec![crate::game::command::InitialMutation::Events(mutations)],
        ..InitialPlan::default()
    };
    let (state, events) = view.preview_initial_mutations(
        state,
        RulesSource::Object(ObjectReference::Live(object)),
        cause,
        initial.mutations.clone(),
    )?;
    Ok((state, initial, events))
}

fn switch(
    view: &MagicEngine,
    before: Option<ObjectId>,
    after: ObjectId,
    since: Option<crate::state::Timestamp>,
    draw_floor: Option<u32>,
) -> MagicEventKind {
    MagicEventKind::StackResolvingChanged {
        game: view.state.active_game_id(),
        flow: view.active_flow_id(),
        before,
        after: Some(after),
        observed_start: since,
        observed_draw_floor: draw_floor,
    }
}

/// Start the next waiting body, if the resolution of `object` caused one.
///
/// `baseline` is the work that the whole command started with. It takes the
/// work of the body, so that the charged work stays the work that ran.
pub(super) fn enter(
    engine: &mut MagicEngine,
    state: MagicState,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    baseline: &mut u64,
) -> Result<(MagicState, Option<Switched>), EngineFault> {
    if !crate::game::event_body::waiting(engine.query_environment().query(&state)) {
        return Ok((state, None));
    }
    let switched = engine.query_staged_state_with_cursor(state.clone(), None, |view| {
        let query = view.rules_query();
        if view.active_flow().stack.live_resolving() != Some(object) {
            return Ok(None);
        }
        let Some((body, mut mutations)) = crate::game::event_body::take_next(&view.state, query)?
        else {
            return Ok(None);
        };
        if evaluation.caller_depth() >= MAXIMUM_CALLER_FRAMES {
            return Err(EngineFault::StateBasedIterationOverflow);
        }
        let stack = &view.active_flow().stack;
        let (since, draw_floor) = (stack.resolving_since, stack.resolving_draw_floor);
        let waiting = modal::remaining_work(query, object, evaluation)?;
        mutations.push(switch(view, Some(object), body, None, None));
        let (state, initial, events) = preview(view, &view.state, object, cause, mutations)?;
        Ok(Some((
            state, initial, events, body, since, draw_floor, waiting,
        )))
    })?;
    let Some((next, initial, events, body, since, draw_floor, waiting)) = switched else {
        return Ok((state, None));
    };
    let mut started = engine.query_staged_state_with_cursor(next.clone(), None, |view| {
        context::Context::load(view.rules_query(), body)?.new_evaluation(view.rules_query())
    })?;
    *baseline = baseline
        .checked_add(started.continuation.state.remaining_work)
        .and_then(|work| work.checked_sub(waiting))
        .ok_or(EngineFault::ProgramEvaluation)?;
    std::mem::swap(evaluation, &mut started);
    forget_finished(engine, &mut started);
    evaluation.caller = Some(Box::new(CallerFrame {
        object,
        since,
        draw_floor,
        evaluation: started,
    }));
    Ok((
        state,
        Some(Switched {
            state: next,
            initial,
            events,
            object: body,
        }),
    ))
}

/// A waiting resolution with no instruction left reads none of its values. It
/// keeps none, so that it names no object that its players may no longer see,
/// such as a creature that left the battlefield.
fn forget_finished(engine: &MagicEngine, waiting: &mut ProgramEvaluation) {
    let cursor = &waiting.continuation.cursor;
    let finished = cursor.frames.is_empty()
        && engine
            .pack
            .verified_program(waiting.program)
            .is_some_and(|(program, _)| {
                program
                    .operations
                    .iter()
                    .skip(cursor.root_next as usize)
                    .all(|operation| matches!(operation, Operation::Return))
            });
    if finished {
        waiting.continuation.registers.values.fill(None);
    }
}

/// Go back to the resolution that waits for the body that just resolved.
pub(super) fn leave(
    engine: &mut MagicEngine,
    state: MagicState,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    baseline: &mut u64,
) -> Result<Switched, EngineFault> {
    let Some(frame) = evaluation.caller.take() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let CallerFrame {
        object,
        since,
        draw_floor,
        evaluation: mut waiting,
    } = *frame;
    let done = evaluation
        .continuation
        .state
        .remaining_work
        .checked_add(evaluation.completed_mode_credit)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let (next, initial, events, remaining) =
        engine.query_staged_state_with_cursor(state, None, |view| {
            let before = view.active_flow().stack.live_resolving();
            let mutation = switch(view, before, object, since, draw_floor);
            let (state, initial, events) =
                preview(view, &view.state, object, cause, vec![mutation])?;
            let query = view.query_environment().query(&state);
            waiting
                .continuation
                .try_map_information_references(|reference| {
                    query
                        .resume_information_reference(reference)
                        .ok_or(EngineFault::ProgramEvaluation)
                })?;
            let remaining = modal::remaining_work(query, object, &waiting)?;
            Ok::<_, EngineFault>((state, initial, events, remaining))
        })?;
    *baseline = baseline
        .checked_add(remaining)
        .and_then(|work| work.checked_sub(done))
        .ok_or(EngineFault::ProgramEvaluation)?;
    *evaluation = waiting;
    Ok(Switched {
        state: next,
        initial,
        events,
        object,
    })
}
