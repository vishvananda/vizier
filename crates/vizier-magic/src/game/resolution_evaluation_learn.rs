//! The Learn program delegates its Lesson branch to the existing component owner.
use super::{Prefix, Step};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    CardComponentId, CauseRef, EvaluationRequest, MagicEventKind, ProgramEvaluation, RulesSource,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|c| c.evaluation.as_ref())
        .is_some_and(|e| matches!(e.requests.front(), Some(EvaluationRequest::LearnLesson(_))))
}
pub(in crate::game) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
) -> Result<Vec<CardComponentId>, EngineFault> {
    let catalog = engine.pack.catalog();
    let lesson = catalog.registries.subtypes.id_for("Lesson");
    let mut candidates = crate::game::outside_game_replacement::candidates(engine, player)?;
    candidates.retain(|component| {
        engine
            .component_definition(*component)
            .and_then(|id| catalog.card(id))
            .and_then(|card| catalog.face(card.default_face))
            .is_some_and(|face| {
                lesson.is_some_and(|lesson| face.type_line.subtypes.contains(&lesson))
            })
    });
    Ok(candidates)
}
pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
) -> Result<(), EngineFault> {
    let InFlightStage::ComponentChoice {
        source,
        candidates: retained,
        chosen: None,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != player
        || *source != Some(cursor.subject.object())
        || *retained != candidates(engine, player)?
        || retained.is_empty()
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
    player: PlayerId,
) -> Result<Step, EngineFault> {
    let candidates = candidates(view, player)?;
    let decision = if candidates.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            player,
            InFlightStage::ComponentChoice {
                source: Some(object),
                candidates,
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
    let Some(EvaluationRequest::LearnLesson(player)) = evaluation.requests.front().cloned() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if player != meta.player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || super::validate(engine, &cursor).is_err()
        || !candidates(engine, player).is_ok_and(|c| c.contains(component))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut plan = BoundaryPlan::default();
    if let Err(error) = revealed_entry(engine, &mut plan.before, player, *component) {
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

fn revealed_entry(
    engine: &MagicEngine,
    events: &mut Vec<MagicEventKind>,
    player: PlayerId,
    component: CardComponentId,
) -> Result<(), EngineFault> {
    crate::game::outside_game_entry::append(engine, events, player, component)?;
    let mut state = engine.state.clone();
    let mut transaction = crate::state::EventTransaction::new(
        &mut state,
        crate::game::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut staged = Vec::new();
    for event in events.iter().cloned() {
        crate::game::opening_hands::stage(
            &mut transaction,
            &mut staged,
            event,
            crate::state::RuleTag(70148),
        )?;
    }
    let state = transaction.state();
    let object = state
        .components
        .get(component)
        .and_then(|c| c.current_object)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let query = engine.query_environment().query(state);
    let viewers = query.participating_players();
    events.extend(crate::game::knowledge::objects_mutations(
        query,
        &RulesSource::Rule(crate::state::RuleTag(70148)),
        &viewers,
        &[object],
    )?);
    Ok(())
}

#[path = "resolution_evaluation_learn_prefix.rs"]
mod prefix;
pub(in crate::game) use prefix::rebuild_component_evaluation;
pub(super) use prefix::try_rebuild_discard;

#[cfg(test)]
#[path = "resolution_evaluation_learn_tests.rs"]
pub(crate) mod tests;
