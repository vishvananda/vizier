//! Commit a token creation before its result becomes visible to the next
//! instruction (608.2c). The result names the tokens that were created after
//! replacement effects (614.1a, 111.1).

use vizier_rules::{Operation, Program, ProposalKind};

use crate::game::evaluator::sequence::block_at;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CommittedEvent, EvaluationValue, MagicEventKind, ObjectReference,
    ProgramEvaluation,
};

/// A program that reads the tokens it creates must resolve in stages.
pub(super) fn required(program: &Program) -> bool {
    fn contains_result(operations: &[Operation]) -> bool {
        operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                    ..
                }
            ) || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(contains_result)
        })
    }
    contains_result(&program.operations)
}

/// Fill the result of the creation that the cursor just passed. The work is one
/// pass over the events of this step. An entry decision can deliver the events
/// in a later step, so an empty step leaves the result for that one.
pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let cursor = &evaluation.continuation.cursor;
    let (operations, next) = match cursor.frames.last() {
        Some(frame) => (
            block_at(&program.operations, &frame.path)
                .map_err(|_| EngineFault::ProgramEvaluation)?,
            frame.next,
        ),
        None => (program.operations.as_slice(), cursor.root_next),
    };
    let Some(Operation::ProposeEventWithResult {
        out,
        kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
        ..
    }) = next
        .checked_sub(1)
        .and_then(|index| operations.get(index as usize))
    else {
        return Ok(());
    };
    let created = events
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ObjectCreated { object, .. } = &event.kind
                && matches!(
                    object
                        .representation
                        .card_like()
                        .map(|card| &card.substrate),
                    Some(CardSubstrate::Token { .. })
                )
            {
                Some(ObjectReference::Live(object.id))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if created.is_empty() {
        return Ok(());
    }
    if created.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let result = evaluation
        .continuation
        .registers
        .values
        .get_mut(usize::from(out.index));
    let Some(Some(EvaluationValue::ObjectSet(objects))) = result else {
        return Err(EngineFault::ProgramEvaluation);
    };
    if objects.is_empty() {
        *objects = created;
    }
    Ok(())
}

#[cfg(test)]
#[path = "resolution_evaluation_creation_result_tests.rs"]
mod tests;
