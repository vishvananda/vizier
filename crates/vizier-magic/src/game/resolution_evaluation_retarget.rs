//! A change of targets that is one instruction of a sequence, as in a spell
//! with more than one chosen mode (rules 115.7 and 700.2d). The resolution
//! goes on after the answer.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability, Program};

use super::Step;
use crate::game::command::{faulted, rejected};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::target_reassignment::{ReassignmentContext, instruction_context};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, TargetSelection,
};
use crate::state::{CauseRef, EvaluationRequest, ProgramEvaluation, RetargetInstruction};

fn changes_targets(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::RetargetStackObject))
}

/// Whether new targets are the one effect of the program, also where a branch
/// holds them. The whole-list owner keeps such a program, and a rebuild must
/// not take it (rules 115.7 and 608.2c).
pub(in crate::game) fn alone(program: &Program) -> bool {
    // Every resolution asks this, so a program without a change stops here.
    changes_targets(program) && vizier_rules::inspect_invocations(program).actions_are_isolated
}

/// Whether new targets are one instruction of a sequence that a rebuild can
/// pause at: something else happens before or after them, such as a payment or
/// a change of control.
pub(in crate::game) fn sequenced(program: &Program) -> bool {
    changes_targets(program)
        && !alone(program)
        && vizier_rules::choice_prefix::staged_gap(program).is_none()
}

pub(super) fn evaluated_request(
    effects: &[ProgramEffect],
    controller: PlayerId,
) -> Option<VecDeque<EvaluationRequest>> {
    let [
        ProgramEffect::RetargetStackObject {
            target,
            chooser,
            rule,
            named,
        },
    ] = effects
    else {
        return None;
    };
    Some(
        [EvaluationRequest::Retarget(Box::new(RetargetInstruction {
            controller,
            target: target.clone(),
            chooser: *chooser,
            rule: *rule,
            named: named.clone(),
        }))]
        .into(),
    )
}

fn instruction(cursor: &InFlightAction) -> Option<&RetargetInstruction> {
    let EvaluationRequest::Retarget(request) = cursor.evaluation.as_ref()?.requests.front()? else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn pending(cursor: &InFlightAction) -> bool {
    instruction(cursor).is_some()
}

fn context(
    engine: &MagicEngine,
    request: &RetargetInstruction,
) -> Result<ReassignmentContext, EngineFault> {
    instruction_context(engine, request).ok_or(EngineFault::InvalidInFlightCursor)
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &RetargetInstruction,
) -> Result<(), EngineFault> {
    let players = &engine.active_game().players;
    if !players.contains_key(&request.controller)
        || !players.contains_key(&request.deciding_player())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    super::proliferate_prefix::rebuild_retarget(engine, object, chooser)
}

/// Whether the state alone gives the evaluation that waits, so that a player
/// view can rebuild the wait.
pub(in crate::game) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    pending(cursor)
        && cursor.evaluation.as_ref().is_some_and(|retained| {
            rebuild(engine, cursor.subject.object(), cursor.decision_player)
                .is_ok_and(|fresh| super::same_pending(engine, &fresh, retained))
        })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &RetargetInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let context = context(engine, request)?;
    if cursor.decision_player != context.chooser
        || !matches!(&cursor.stage, InFlightStage::Targets { groups, choices }
            if MagicEngine::target_groups_match(groups, &context.groups)
                && *choices == context.base_choices)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

/// Ask for the new targets, or go on if no target can change. A change of
/// control comes before the question (rule 608.2c).
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &RetargetInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let context = context(view, request)?;
    let mut plan = super::resolution_prefix(view, object);
    let decision = if context.groups.is_empty() {
        plan.post_middle.extend(
            context
                .changes(None)
                .ok_or(EngineFault::ProgramEvaluation)?,
        );
        evaluation.requests.pop_front();
        None
    } else {
        plan.post_middle.extend(context.take_control());
        Some((
            context.chooser,
            InFlightStage::Targets {
                groups: context.groups,
                choices: context.base_choices,
            },
        ))
    };
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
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

/// The answer of the chooser. No selection keeps every target.
pub(in crate::game) fn resume_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    selections: Option<&[TargetSelection]>,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let request = instruction(cursor)?;
    let InFlightStage::Targets { groups, .. } = &cursor.stage else {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    };
    let selected = match selections {
        None => None,
        Some(selections) => {
            if selections
                .iter()
                .any(|selection| !selection.divisions.is_empty())
            {
                return Some(rejected(CommandRejection::IllegalTargetDecision));
            }
            let Some(choices) = crate::game::target_selection::validate(groups, selections) else {
                return Some(rejected(CommandRejection::IllegalTargetDecision));
            };
            Some(choices)
        }
    };
    let object = cursor.subject.object();
    let mut plan = super::resolution_prefix(engine, object);
    let context = match context(engine, request) {
        Ok(context) => context,
        Err(error) => return Some(faulted(error)),
    };
    let Some(events) = context.changes(selected.as_ref()) else {
        return Some(rejected(CommandRejection::IllegalTargetDecision));
    };
    plan.post_middle.extend(events);
    let mut evaluation = cursor.evaluation.clone().expect("retarget evaluation");
    evaluation.requests.pop_front();
    Some(super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    ))
}
