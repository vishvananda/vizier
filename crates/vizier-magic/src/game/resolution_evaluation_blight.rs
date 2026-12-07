//! CR 701.68: choose one controlled creature when the blight instruction executes.
use super::Step;
use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{BlightInstruction, CauseRef, EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<EvaluationRequest> {
    let [
        crate::game::evaluator::ProgramEffect::CoreAction(
            crate::game::evaluator::CoreActionEffect::PerformBlight { controller, amount },
        ),
    ] = effects
    else {
        return None;
    };
    Some(EvaluationRequest::PerformBlight(BlightInstruction {
        controller: *controller,
        amount: *amount,
    }))
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: BlightInstruction,
) -> Result<(), EngineFault> {
    if request.amount == 0
        || !engine
            .active_game()
            .players
            .contains_key(&request.controller)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn candidates(engine: &MagicEngine, controller: PlayerId) -> Vec<ObjectId> {
    let mut result = super::super::keyword_action_blight::objects(engine, controller, 1);
    result.sort_unstable();
    result
}

fn instruction(cursor: &InFlightAction) -> Option<BlightInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::PerformBlight(request) => Some(*request),
        _ => None,
    }
}

pub(in crate::game) fn current_candidates(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionAbility(object)
        || !engine.rules_query().is_resolving_object(object)
    {
        return None;
    }
    Some(candidates(engine, instruction(cursor)?.controller))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: BlightInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let expected = candidates(engine, request.controller);
    if expected.is_empty()
        || cursor.decision_player != request.controller
        || !matches!(&cursor.stage, InFlightStage::ObjectChoice { candidates, chosen } if *candidates == expected && chosen.is_empty())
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
    request: BlightInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let candidates = candidates(view, request.controller);
    let decision = if candidates.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.controller,
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        ))
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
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

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: ObjectId,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(request) = instruction(cursor) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let plan = (|| {
        if !candidates(engine, request.controller).contains(&selected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut plan = super::resolution_prefix(engine, object);
        super::super::source_counter::change(
            &*engine,
            &crate::state::ObjectReference::Live(selected),
            vizier_content_magic::CounterKind::MinusOneMinusOne.runtime_tag(),
            i64::from(request.amount),
            &mut plan.before,
        )?;
        Ok(plan)
    })();
    let plan = match plan {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let mut evaluation = cursor.evaluation.clone().expect("validated blight request");
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}
