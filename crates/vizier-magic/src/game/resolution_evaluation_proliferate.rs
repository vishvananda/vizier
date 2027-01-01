//! A proliferate decision chooses permanents and players together at resolution.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{Step, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    CauseRef, EvaluationRequest, MagicEventKind, ObjectRole, PerformedKeywordAction,
    PlayerParticipation, ProgramEvaluation, ProliferateInstruction, ZoneKind,
};

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: ProliferateInstruction,
) -> Result<(), EngineFault> {
    if request.total().is_none()
        || !engine
            .active_game()
            .players
            .get(&request.controller)
            .is_some_and(|player| player.participation == PlayerParticipation::Playing)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn candidates(engine: &MagicEngine) -> (Vec<ObjectId>, Vec<PlayerId>) {
    let mut objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            engine.state.objects().get(*id).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })
        })
        .collect::<Vec<_>>();
    objects.sort_unstable();
    let players = engine
        .active_game()
        .players
        .iter()
        .filter_map(|(id, state)| {
            (state.participation == PlayerParticipation::Playing).then_some(*id)
        })
        .collect();
    (objects, players)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: ProliferateInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let tag = vizier_rules::PROLIFERATE_TOTAL_CAPTURE;
    if program.captures.iter().any(|capture| capture.tag == tag) {
        let continuation = &evaluation.continuation;
        let position = super::staged_prefix::waiting_position(&continuation.cursor)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        if vizier_rules::choice_prefix::proliferation_count(program, &position).is_some()
            && (continuation.state.invalid_captures.contains(&tag)
                || !matches!(continuation.state.captures.get(&tag),
                    Some(crate::state::EvaluationValue::Int(value)) if Some(*value) == request.total()))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    let (objects, players) = candidates(engine);
    if cursor.decision_player != request.controller
        || !matches!(&cursor.stage, InFlightStage::ProliferateChoice {
            objects: offered_objects,
            players: offered_players,
        } if *offered_objects == objects && *offered_players == players)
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
    request: ProliferateInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let (objects, players) = candidates(view);
    let (state, initial, events) =
        stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    // The evaluator applied count replacements before issuing this request.
    // Keep that exact total for the whole sequence, even if an earlier
    // answer changes the characteristics of a source of a replacement.
    if request.completed == 0
        && let Some(value) = evaluation
            .continuation
            .state
            .captures
            .get_mut(&vizier_rules::PROLIFERATE_TOTAL_CAPTURE)
    {
        *value = crate::state::EvaluationValue::Int(request.remaining);
    }
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.controller,
            InFlightStage::ProliferateChoice { objects, players },
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn append_counter_changes(
    engine: &MagicEngine,
    objects: &[ObjectId],
    players: &[PlayerId],
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    for object in objects {
        let state = engine
            .state
            .objects()
            .get(*object)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        for (&kind, &before) in &state.counters {
            if before.get() > 0 {
                plan.before.push(MagicEventKind::ObjectCounterChanged {
                    object: *object,
                    kind,
                    before,
                    after: before
                        .checked_add(1.into())
                        .map_err(|_| EngineFault::ProgramEvaluation)?,
                    by: None,
                });
            }
        }
    }
    for player in players {
        let state = engine
            .active_game()
            .players
            .get(player)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        for (&kind, &before) in &state.counters {
            if before.get() > 0 {
                plan.before.push(MagicEventKind::PlayerCounterChanged {
                    game: engine.state.active_game_id(),
                    player: *player,
                    kind,
                    before,
                    after: before
                        .checked_add(1.into())
                        .map_err(|_| EngineFault::ProgramEvaluation)?,
                });
            }
        }
    }
    Ok(())
}

fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
    players: &[PlayerId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::Proliferate(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut plan = BoundaryPlan::default();
    append_counter_changes(engine, objects, players, &mut plan)?;
    // One event for each time, also when nothing was chosen (CR 701.34a).
    plan.after.push(MagicEventKind::KeywordActionPerformed {
        game: engine.state.active_game_id(),
        player: request.controller,
        action: PerformedKeywordAction::Proliferate,
        amount: 0,
        object: None,
        other: None,
    });
    request.remaining = request
        .remaining
        .checked_sub(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    if request.remaining == 0 {
        evaluation.requests.pop_front();
        evaluation
            .continuation
            .state
            .captures
            .remove(&vizier_rules::PROLIFERATE_TOTAL_CAPTURE);
    } else {
        request.completed = request
            .completed
            .checked_add(1)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    Ok(plan)
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseProliferate {
        decision_id,
        decision_revision,
        ref objects,
        ref players,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, origin_meta) = match engine.stored_resume(meta, &command) {
        Ok((key, stored)) => (key, stored.meta),
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(mut cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::Proliferate(request)) = evaluation.requests.front() else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let (offered_objects, offered_players) = candidates(engine);
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || validate(engine, &cursor, *request).is_err()
        || objects.iter().copied().collect::<BTreeSet<_>>().len() != objects.len()
        || players.iter().copied().collect::<BTreeSet<_>>().len() != players.len()
        || objects.iter().any(|id| !offered_objects.contains(id))
        || players.iter().any(|id| !offered_players.contains(id))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let subject = cursor.subject.object();
    let prefix = match apply_answer(engine, &mut evaluation, objects, players) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    cursor.evaluation = Some(evaluation.clone());
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    let outcome = super::run(
        engine,
        origin_meta,
        subject,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    );
    engine.record_resumed_outcome(key, meta, command, outcome)
}
