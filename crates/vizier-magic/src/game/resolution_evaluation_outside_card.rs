//! One card from outside the game (rule 400.11), for a wish and for the
//! Lesson of Learn (rule 701.48a). The chooser alone sees the candidates.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Prefix, Step};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    CardComponentId, CauseRef, EvaluationRequest, MagicEventKind, OutsideCardInstruction,
    ProgramEvaluation, RuleTag, RulesSource, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|c| c.evaluation.as_ref())
        .is_some_and(|e| matches!(e.requests.front(), Some(EvaluationRequest::OutsideCard(_))))
}

/// The evaluation that waits for this choice, rebuilt from the position.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    // Learn also answers its own yes-or-no questions.
    if vizier_content_magic::decode_learn(program) {
        prefix::rebuild_component_evaluation(engine, object, player)
    } else {
        super::request_prefix::rebuild_outside_card(engine, object, player)
    }
}

/// The request of a rebuilt choice.
pub(in crate::game) fn request(
    evaluation: &ProgramEvaluation,
) -> Result<&OutsideCardInstruction, EngineFault> {
    let Some(EvaluationRequest::OutsideCard(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    Ok(request)
}

pub(super) fn validate(
    cursor: &InFlightAction,
    request: &OutsideCardInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::ComponentChoice {
        source,
        candidates: retained,
        chosen: None,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != request.player
        || *source != Some(cursor.subject.object())
        || *retained != request.candidates
        || retained.is_empty()
        || retained.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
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
    request: &OutsideCardInstruction,
) -> Result<Step, EngineFault> {
    // With no card to choose, nothing happens (rule 609.3).
    let decision = if request.candidates.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.player,
            InFlightStage::ComponentChoice {
                source: Some(object),
                candidates: request.candidates.clone(),
                chosen: None,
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
    command: &MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseComponent {
        decision_id,
        decision_revision,
        component,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let key = engine.resume_key(meta, command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::OutsideCard(request)) = evaluation.requests.front().cloned() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if request.player != meta.player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || super::validate(engine, &cursor).is_err()
        || !request.candidates.contains(component)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut plan = BoundaryPlan::default();
    if let Err(error) = entry(engine, &mut plan.before, &request, *component) {
        return faulted(error);
    }
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    let outcome = super::run(
        engine,
        cursor.meta,
        cursor.subject.object(),
        evaluation,
        Some(Prefix::FinishRequest(plan)),
    );
    engine.record_resumed_outcome(key, meta, command.clone(), outcome)
}

/// The chosen card comes into its zone. A shown card becomes known to every
/// player, and a card that goes on a library becomes known to its chooser
/// (rule 400.11b).
fn entry(
    engine: &MagicEngine,
    events: &mut Vec<MagicEventKind>,
    request: &OutsideCardInstruction,
    component: CardComponentId,
) -> Result<(), EngineFault> {
    let zone = if request.top_of_library {
        ZoneKind::Library
    } else {
        ZoneKind::Hand
    };
    crate::game::outside_game_entry::append_to(engine, events, request.player, component, zone)?;
    if !request.reveal && !request.top_of_library {
        return Ok(());
    }
    let mut state = engine.state.clone();
    let mut transaction = crate::state::EventTransaction::new(
        &mut state,
        crate::game::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut staged = Vec::new();
    for event in events.iter().cloned() {
        crate::game::opening_hands::stage(&mut transaction, &mut staged, event, RuleTag(400))?;
    }
    let state = transaction.state();
    let object = state
        .components
        .get(component)
        .and_then(|c| c.current_object)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let query = engine.query_environment().query(state);
    let viewers = if request.reveal {
        query.participating_players()
    } else {
        vec![request.player]
    };
    events.extend(crate::game::knowledge::objects_mutations(
        query,
        &RulesSource::Rule(RuleTag(400)),
        &viewers,
        &[object],
    )?);
    Ok(())
}

#[path = "resolution_evaluation_learn_prefix.rs"]
mod prefix;
pub(super) use prefix::try_rebuild_discard;

#[cfg(test)]
#[path = "resolution_evaluation_learn_tests.rs"]
pub(crate) mod tests;
