//! Commit a movement proposal before its result becomes visible to the next instruction.

use std::collections::BTreeSet;
use vizier_rules::{Operation, ProposalKind};

use crate::game::evaluator::{ProgramEffect, sequence::block_at};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, EvaluatedProposal, EvaluatedZoneMove, EvaluationValue, MagicEventKind,
    ObjectReference, ProgramEvaluation, TargetRef, ZoneMoveReason, ZoneTransition,
};

pub(super) fn plan(
    engine: &MagicEngine,
    effects: &mut [ProgramEffect],
) -> Result<bool, EngineFault> {
    let [effect] = effects else { return Ok(false) };
    let ProgramEffect::MoveObjectsWithResult {
        objects,
        destination,
        controller,
        enters_tapped,
    } = effect
    else {
        return Ok(false);
    };
    let query = engine.rules_query();
    let moves = objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(id) if query.object(*id).is_some() => Some(*id),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .map(|id| {
            Ok(EvaluatedZoneMove {
                target: TargetRef::Object(id),
                destination: *destination,
                controller: controller
                    .or_else(|| query.owner(id))
                    .ok_or(EngineFault::SpellOwner)?,
                enters_tapped: *enters_tapped,
            })
        })
        .collect::<Result<_, EngineFault>>()?;
    *effect = ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { moves });
    Ok(true)
}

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
    let (path, next) = cursor
        .frames
        .last()
        .map_or((&[][..], cursor.root_next), |frame| {
            (frame.path.as_slice(), frame.next)
        });
    let operations =
        block_at(&program.operations, path).map_err(|_| EngineFault::ProgramEvaluation)?;
    let Some(Operation::ProposeEventWithResult {
        out,
        kind: ProposalKind::ZoneMove,
        inputs,
    }) = next
        .checked_sub(1)
        .and_then(|index| operations.get(index as usize))
    else {
        return Ok(());
    };
    let registers = &mut evaluation.continuation.registers.values;
    let invalid = EngineFault::ProgramEvaluation;
    let input_register = inputs.first().ok_or(invalid)?;
    let Some(EvaluationValue::ObjectSet(input)) = registers
        .get(usize::from(input_register.index))
        .and_then(Option::as_ref)
    else {
        return Err(invalid);
    };
    let origins = input
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(id) => Some(*id),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<BTreeSet<_>>();
    let result = registers.get_mut(usize::from(out.index)).ok_or(invalid)?;
    if !matches!(result, Some(EvaluationValue::ObjectSet(objects)) if objects.is_empty()) {
        return Err(invalid);
    }
    let mut before = Vec::new();
    let mut after = Vec::new();
    for transition in committed_moves(events, origins) {
        before.push(ObjectReference::LastKnown(transition.last_known.id));
        after.extend(
            transition
                .successors
                .iter()
                .map(|successor| ObjectReference::Live(successor.object.id)),
        );
    }
    if after.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    *result = Some(EvaluationValue::ObjectSet(before));
    let capture = vizier_rules::zone_move_arrivals_capture(*out).ok_or(invalid)?;
    evaluation
        .continuation
        .state
        .captures
        .insert(capture.tag, EvaluationValue::ObjectSet(after));
    Ok(())
}

pub(super) fn committed_before(
    events: &[CommittedEvent],
    origins: BTreeSet<vizier_core::ObjectId>,
) -> Vec<ObjectReference> {
    committed_moves(events, origins)
        .map(|transition| ObjectReference::LastKnown(transition.last_known.id))
        .collect()
}

fn committed_moves(
    events: &[CommittedEvent],
    mut origins: BTreeSet<vizier_core::ObjectId>,
) -> impl Iterator<Item = &ZoneTransition> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(move |transition| {
            transition.reason == ZoneMoveReason::Ordinary && origins.remove(&transition.old_object)
        })
}
