//! Rebuild a modal occurrence without applying earlier modes' committed effects.
//! Only straight-line, output-free instructions have a reconstructible prefix.
use super::context::Context;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation, Program, ProposalKind};

pub(super) fn retained_position(engine: &MagicEngine, object: ObjectId) -> Option<u32> {
    engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object() == object)
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.mode_ordinal)
}

pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let Some(position) = position else {
        return Ok(evaluation);
    };
    if position == 0 || position > 64 || evaluation.mode_ordinal.is_none() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut available = 16_384_u64;
    for _ in 0..1024 {
        if evaluation.mode_ordinal == Some(position) {
            return Ok(evaluation);
        }
        if evaluation
            .mode_ordinal
            .is_none_or(|current| current > position)
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let operation = program
            .operations
            .get(evaluation.continuation.cursor.root_next as usize)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let prior_counter =
            vizier_content_magic::CounterPaymentSpec::fixed_mana_mode(program).is_some();
        let prior_counter_action = prior_counter
            && matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    ..
                }
            );
        let prior_destruction = is_target_destruction(program);
        if !(output_free(operation) || prior_counter_action || prior_destruction)
            || !evaluation.continuation.cursor.frames.is_empty()
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        // This dry interpreter emits proposals; the graph already contains the
        // committed effects. No answer, mutation or proposal is reapplied here.
        let prior_reveal = matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget { target_spec: 1, .. },
                Operation::ApplyAction {
                    kind: ActionKind::TurnSourceFaceUp,
                    ..
                },
                Operation::Return
            ]
        );
        // A completed counter tax can have retired its sole target. Its dry
        // replay consumes the same bounded instruction work with no output.
        if chunk.fizzled && !prior_reveal && !prior_counter && !prior_destruction {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if chunk.fizzled && (prior_reveal || prior_destruction) {
            evaluation.continuation.state.remaining_work = 0;
        }
        if chunk.complete || chunk.fizzled {
            evaluation = super::modal::next(query, &context, &evaluation)?
                .ok_or(EngineFault::InvalidInFlightCursor)?;
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

fn output_free(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ValidateTarget { .. }
            | Operation::ProposeEvent {
                kind: ProposalKind::CounterChange
                    | ProposalKind::CreateToken
                    | ProposalKind::Draw
                    | ProposalKind::LifeChange,
                ..
            }
            | Operation::ApplyAction {
                kind: ActionKind::SearchBasicLandToBattlefield
                    | ActionKind::Proliferate
                    | ActionKind::ShuffleLibrary
                    | ActionKind::TurnSourceFaceUp,
                ..
            }
            | Operation::Return
    )
}

fn is_target_destruction(program: &Program) -> bool {
    matches!(
        program.operations.as_slice(),
        [
            Operation::ValidateTarget { target, target_spec: 1 },
            Operation::ConstBool { out: regeneration, .. },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return
        ] if program.parameters.as_slice() == [*target]
            && inputs.as_slice() == [*target, *regeneration]
    )
}
