//! An instruction that copies an object on the stack beside other
//! instructions. Its controller chooses the new targets as the copies are put
//! onto the stack, and then the program goes on (rules 608.2c and 707.10c).
//!
//! Work: linear in the program and in the targets that the copies offer.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability, Program};

use super::Step;
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, TargetSelection,
};
use crate::state::{
    CastMethod, CauseRef, EvaluationRequest, ObjectRole, ProgramEvaluation, StackChoices,
    StackCopyInstruction,
};

/// Whether the program copies an object on the stack and does something else
/// too. A program whose one effect is the copy has its own path.
pub(super) fn sequenced(program: &Program) -> bool {
    // Every resolution asks this, so a program without a copy stops here.
    program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::CopyStackObject))
        && !vizier_rules::inspect_invocations(program).actions_are_isolated
        && !vizier_content_magic::casualty::is_marked_copy_program(program)
}

pub(super) fn evaluated_request(
    effects: &[ProgramEffect],
    controller: PlayerId,
) -> Option<VecDeque<EvaluationRequest>> {
    let [
        ProgramEffect::CopyStackObject {
            loyalty_x,
            source,
            count,
            may_choose_new_targets,
            controller: copies_of,
            exceptions,
            permanent_exceptions,
        },
    ] = effects
    else {
        return None;
    };
    Some(
        [EvaluationRequest::StackCopy(StackCopyInstruction {
            source: source.clone(),
            // The player who controls the copies also chooses their new
            // targets (rule 707.10c).
            controller: copies_of.unwrap_or(controller),
            count: *count,
            loyalty_x: *loyalty_x,
            may_choose_new_targets: *may_choose_new_targets,
            exceptions: *exceptions,
            permanent_exceptions: *permanent_exceptions,
        })]
        .into(),
    )
}

fn instruction(cursor: &InFlightAction) -> Option<&StackCopyInstruction> {
    let EvaluationRequest::StackCopy(request) = cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn pending(cursor: &InFlightAction) -> bool {
    instruction(cursor).is_some()
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &StackCopyInstruction,
) -> Result<(), EngineFault> {
    if request.count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !engine
            .active_game()
            .players
            .contains_key(&request.controller)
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
    super::proliferate_prefix::rebuild_stack_copy(engine, object, chooser)
}

/// Whether every object above a resolving object is a copy that its sequence
/// made, so that the stack of a player view can be rebuilt at a later wait.
pub(in crate::game) fn proves_own_copies(
    engine: &MagicEngine,
    object: ObjectId,
    above: &[ObjectId],
) -> bool {
    // A spell has no ability. It copies in one of its modes.
    let copies = copies_in_a_mode(engine, object)
        || engine
            .rules_query()
            .resolution_ability(object)
            .and_then(|ability| engine.pack.catalog().program(ability.program))
            .is_some_and(sequenced);
    copies
        && above.iter().all(|copy| {
            engine
                .state
                .objects()
                .get(*copy)
                .is_some_and(|object| match &object.role {
                    ObjectRole::Spell(spell) => matches!(spell.cast_via, CastMethod::Copy),
                    ObjectRole::StackAbility(ability) => ability.is_copy,
                    ObjectRole::ZoneCard
                    | ObjectRole::Permanent(_)
                    | ObjectRole::InherentAbility(_)
                    | ObjectRole::Emblem { .. } => false,
                })
        })
}

/// Whether a chosen mode of the resolving object copies an object on the
/// stack and another chosen mode does something else (rule 700.2d).
fn copies_in_a_mode(engine: &MagicEngine, object: ObjectId) -> bool {
    let query = engine.rules_query();
    let Ok(context) = super::context::Context::load(query, object) else {
        return false;
    };
    let modes = super::modal::occurrences(query, &context);
    modes > 1
        && (1..=modes).any(|ordinal| {
            super::modal::occurrence_program(query, &context, ordinal).is_ok_and(|(program, _)| {
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::CopyStackObject))
            })
        })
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
    request: &StackCopyInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    let context =
        crate::game::copy_spell::instruction_context(engine, cursor.subject.object(), request)?;
    if cursor.decision_player != request.controller
        || !matches!(&cursor.stage, InFlightStage::Targets { groups, choices }
            if MagicEngine::target_groups_match(groups, &context.groups)
                && *choices == context.base_choices)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

/// Ask for the new targets, or put the copies onto the stack if there are no
/// targets to change.
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &StackCopyInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let context = crate::game::copy_spell::instruction_context(view, object, request)?;
    let mut plan = super::resolution_prefix(view, object);
    let decision = if context.groups.is_empty() {
        append_copies(view, &context, None, &mut plan)?;
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.controller,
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

fn append_copies(
    engine: &MagicEngine,
    context: &crate::game::copy_spell::CopyContext,
    selected: Option<&StackChoices>,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    plan.post_middle
        .extend(crate::game::copy_spell::created_copies(
            engine, context, selected,
        )?);
    Ok(())
}

/// The answer of the controller of the copies. No selection keeps every target
/// (rule 707.10c).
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
    let context = match crate::game::copy_spell::instruction_context(engine, object, request) {
        Ok(context) => context,
        Err(error) => return Some(faulted(error)),
    };
    if selected
        .as_ref()
        .is_some_and(|selected| !crate::game::copy_spell::new_targets_agree(&context, selected))
    {
        return Some(rejected(CommandRejection::IllegalTargetDecision));
    }
    if let Err(error) = append_copies(engine, &context, selected.as_ref(), &mut plan) {
        return Some(faulted(error));
    }
    let mut evaluation = cursor.evaluation.clone().expect("copy evaluation");
    evaluation.requests.pop_front();
    Some(super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    ))
}
