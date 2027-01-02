//! CR 701.36: choose anew after each copy has entered the battlefield.
use super::{Step, context::Context};
use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CardSubstrate, CauseRef, EvaluationRequest, ObjectRole, PopulateInstruction, ProgramEvaluation,
    ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: PopulateInstruction,
) -> Result<(), EngineFault> {
    if request.remaining <= 0
        || !engine
            .active_game()
            .players
            .contains_key(&request.controller)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn candidates(
    engine: &MagicEngine,
    controller: PlayerId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let mut result = Vec::new();
    for id in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(object) = engine.state.objects().get(*id) else {
            continue;
        };
        if engine.controller(*id) != Some(controller)
            || !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || !object
                .representation
                .card_like()
                .is_some_and(|card| matches!(card.substrate, CardSubstrate::Token { .. }))
        {
            continue;
        }
        let current = engine
            .current_characteristics(*id)
            .map_err(|_| EngineFault::Characteristics)?;
        if engine
            .pack
            .creature_type()
            .is_some_and(|creature| current.type_line.card_types.contains(&creature))
        {
            result.push(*id);
        }
    }
    result.sort_unstable();
    Ok(result)
}

fn instruction(cursor: &InFlightAction) -> Option<PopulateInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::Populate(request) => Some(*request),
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
    candidates(engine, instruction(cursor)?.controller).ok()
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: PopulateInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let expected = candidates(engine, request.controller)?;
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
    request: PopulateInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let candidates = candidates(view, request.controller)?;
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
    let context = match Context::load(engine.rules_query(), object) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let plan = (|| {
        if !candidates(engine, request.controller)?.contains(&selected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let card = engine
            .state
            .objects()
            .get(selected)
            .and_then(|object| object.representation.card_like())
            .ok_or(EngineFault::Characteristics)?;
        let CardSubstrate::Token { definition, .. } = card.substrate else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let source = context.source(engine.rules_query(), object)?;
        let mut plan = super::resolution_prefix(engine, object);
        let copies = crate::game::token_creation::plan_copy_after(
            engine,
            &source,
            request.controller,
            definition,
            selected,
            &plan.before,
        )?;
        plan.before.extend(copies);
        Ok(plan)
    })();
    let plan = match plan {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    // A rule that replaces the creation asks in this same resolution, so its
    // question continues the cursor of the choice of the token.
    engine.in_flight = Some(cursor.clone());
    if let Some(outcome) = super::token_order::pause(engine, meta, &plan, Some(selected), &[]) {
        return outcome;
    }
    let mut evaluation = cursor
        .evaluation
        .clone()
        .expect("validated populate request");
    if let Some(EvaluationRequest::Populate(next)) = evaluation.requests.front_mut() {
        next.remaining -= 1;
        if next.remaining == 0 {
            evaluation.requests.pop_front();
        }
    }
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<crate::state::EvaluationRequest> {
    let [
        crate::game::evaluator::ProgramEffect::CoreAction(
            crate::game::evaluator::CoreActionEffect::Populate { controller, times },
        ),
    ] = effects
    else {
        return None;
    };
    Some(crate::state::EvaluationRequest::Populate(
        crate::state::PopulateInstruction {
            controller: *controller,
            remaining: *times,
        },
    ))
}
