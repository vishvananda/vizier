//! Reconstruct the canonical ordered attachment choice from public references.
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

pub(in crate::game) fn optional_attachment(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .stack_ability(object)
        .and_then(|ability| engine.pack.catalog().program(ability.program))
        .is_some_and(
            vizier_content_magic::attached_destroy_damage_program::is_optional_reattachment,
        )
}

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let (program, _) = engine.pack.verified_program(context.program())?;
    if !vizier_content_magic::attached_destroy_damage_program::is_reattachment(program) {
        return None;
    }
    Some(rebuild(engine, object, chooser))
}
fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let mut available = report.worst_case_work;
    for operation in &program.operations {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
        if chunk.fizzled || chunk.complete {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            }
        ) {
            let request = super::object_selection::evaluated_request(&chunk.effects)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            evaluation.requests.push_back(request);
            if chooser.is_some_and(|chooser| {
                super::object_selection::current(evaluation.requests.front())
                    .map_or(true, |r| r.player != chooser)
            }) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
        // The complete canonical decoder proves the preceding actions, proposals,
        // operands and order. Interpret them only to recover live typed registers.
        // Their committed destruction/damage must never run through a planner here.
    }
    Err(EngineFault::InvalidInFlightCursor)
}
