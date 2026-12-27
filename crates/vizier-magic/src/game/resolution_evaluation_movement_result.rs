//! Commit a movement proposal before its result becomes visible to the next instruction.

use std::collections::BTreeSet;
use vizier_rules::{Operation, ProposalKind};

use crate::game::evaluator::{CoreActionEffect, ProgramEffect, sequence::block_at};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, EvaluatedProposal, EvaluatedZoneMove, EvaluationValue, MagicEventKind,
    ObjectReference, ProgramEvaluation, TargetRef, ZoneKind, ZoneMoveReason, ZoneTransition,
};

pub(super) fn plan(
    engine: &MagicEngine,
    effects: &mut [ProgramEffect],
) -> Result<bool, EngineFault> {
    // The arrival effects of the moved objects stand before their move.
    let Some((effect, earlier)) = effects.split_last_mut() else {
        return Ok(false);
    };
    if !earlier
        .iter()
        .all(|effect| matches!(effect, ProgramEffect::EntryContinuousEffect { .. }))
    {
        return Ok(false);
    }
    let ProgramEffect::MoveObjectsWithResult {
        objects,
        destination,
        controller,
        enters_tapped,
        entry_counters,
        face_down,
    } = effect
    else {
        return Ok(false);
    };
    let query = engine.rules_query();
    if let Some(viewer) = *face_down {
        if *destination != query.location(ZoneKind::Exile, None) {
            return Err(EngineFault::ProgramEvaluation);
        }
        *effect = ProgramEffect::CoreAction(CoreActionEffect::ExileSetFaceDown {
            objects: std::mem::take(objects),
            viewer,
        });
        return Ok(true);
    }
    // The countered entry plans the moves with their counters. Its
    // controller, when it is not each owner, is the controller of the ability.
    if let Some((counter, amount)) = *entry_counters {
        if *destination != query.location(ZoneKind::Battlefield, None) {
            return Err(EngineFault::ProgramEvaluation);
        }
        *effect = ProgramEffect::CoreAction(CoreActionEffect::ReturnWithCounters {
            objects: std::mem::take(objects),
            owners_control: controller.is_none(),
            tapped: *enters_tapped,
            counter,
            amount,
        });
        return Ok(true);
    }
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

/// Cards that enter with a question move when the last answer is given, after
/// the instruction that moved them was evaluated. Record its result then.
pub(super) fn observe_answered(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let moved = events
        .iter()
        .any(|event| matches!(event.kind, MagicEventKind::ZoneChanged(_)));
    let open = evaluation.requests.is_empty()
        && instruction(engine, evaluation)?.is_some_and(|(out, _)| {
            matches!(
                evaluation
                    .continuation
                    .registers
                    .values
                    .get(usize::from(out.index)),
                Some(Some(EvaluationValue::ObjectSet(objects))) if objects.is_empty()
            )
        });
    if moved && open {
        observe(engine, evaluation, events)?;
    }
    Ok(())
}

/// The result and input registers of the movement instruction that the cursor
/// has just passed.
fn instruction<'a>(
    engine: &'a MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<Option<(vizier_rules::Register, &'a [vizier_rules::Register])>, EngineFault> {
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
        return Ok(None);
    };
    Ok(Some((*out, inputs)))
}

pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let Some((out, inputs)) = instruction(engine, evaluation)? else {
        return Ok(());
    };
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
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
    let graveyard = graveyard_departures(engine, program, events, origins.clone(), out);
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
    let capture = vizier_rules::zone_move_arrivals_capture(out).ok_or(invalid)?;
    evaluation
        .continuation
        .state
        .captures
        .insert(capture.tag, EvaluationValue::ObjectSet(after));
    if let Some((tag, objects)) = graveyard {
        evaluation
            .continuation
            .state
            .captures
            .insert(tag, EvaluationValue::ObjectSet(objects));
    }
    Ok(())
}

/// The capture of the objects that the instruction of `result` put into a
/// graveyard, with its value, when the program declares it. One pass over the
/// moves of the instruction.
pub(super) fn graveyard_departures(
    engine: &MagicEngine,
    program: &vizier_rules::Program,
    events: &[CommittedEvent],
    origins: BTreeSet<vizier_core::ObjectId>,
    result: vizier_rules::Register,
) -> Option<(u16, Vec<ObjectReference>)> {
    let capture = vizier_rules::graveyard_departures_capture(result)
        .filter(|capture| program.captures.contains(capture))?;
    let query = engine.rules_query();
    let regions = &query.active_game().regions;
    let objects = committed_moves(events, origins)
        .filter(|transition| {
            transition.successors.iter().any(|successor| {
                regions
                    .get(successor.to.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Graveyard)
            })
        })
        .map(|transition| ObjectReference::LastKnown(transition.last_known.id))
        .collect();
    Some((capture.tag, objects))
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
            matches!(
                transition.reason,
                ZoneMoveReason::Ordinary | ZoneMoveReason::Mill
            ) && origins.remove(&transition.old_object)
        })
}
