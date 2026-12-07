//! Rebuild an initial object selection from its typed operands and retained state.
//! Rebuild committed public choices without reapplying earlier effects.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::evaluator::{RuntimeValue, operation_work};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    ObjectReference, ObjectRole, ProgramEvaluation, TargetRef, VisibilityScope, ZoneKind,
};
use vizier_content_magic::public_object_selection::{TargetedPrefix, decode_prefixed};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, Program};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    if let Some(result) = super::attached_choice_prefix::try_rebuild(engine, object, Some(chooser))
    {
        return result;
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let committed_pump = super::optional_equipment::has_committed_pump(engine, object, program)?;
    skip_committed_prefix(engine, program, &mut evaluation)?;
    let mut available = evaluation.continuation.state.remaining_work;
    for _ in 0..128 {
        let operation = evaluation
            .continuation
            .next_instruction(program)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let selection = matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            }
        );
        let committed = committed_pump && super::committed_prefix_operation(operation);
        if !selection
            && !committed
            && !super::read_only_operation(operation)
            && !matches!(operation, Operation::If { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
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
        if selection {
            let request = super::object_selection::evaluated_request(&chunk.effects)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            evaluation.requests.push_back(request);
            if super::object_selection::current(evaluation.requests.front())?.player != chooser {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
        if committed_pump && let Operation::ValidateTarget { target, .. } = operation {
            // The exact existing effect already witnesses successful validation
            // before the pump could change the target's characteristics.
            evaluation
                .continuation
                .state
                .invalid_registers
                .remove(&target.index);
        }
        if !committed && !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

fn skip_committed_prefix(
    engine: &MagicEngine,
    program: &Program,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let Some(decoded) = decode_prefixed(program) else {
        return Ok(());
    };
    let target = decoded.target;
    let Some(RuntimeValue::Target(target_value @ TargetRef::Object(object))) = evaluation
        .continuation
        .registers
        .values
        .get(usize::from(target.index))
        .and_then(Option::as_ref)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let query = engine.rules_query();
    match decoded.prefix {
        TargetedPrefix::Counter => {
            if super::super::zone_move::counter_request(query, target_value)?.is_some() {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
        TargetedPrefix::ReturnToOwnerHand => {
            let mut previous = ObjectReference::Live(*object);
            query
                .resume_information_reference(&mut previous)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let ObjectReference::LastKnown(previous) = previous else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            let snapshot = query
                .last_known(previous)
                .filter(|snapshot| {
                    snapshot.visibility == VisibilityScope::Public
                        && snapshot.object.location == query.location(ZoneKind::Battlefield, None)
                        && matches!(snapshot.object.role, ObjectRole::Permanent(_))
                })
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            // The historical owner and their hand's location are public.
            // The successor's identity and the hand's contents stay unbound.
            let (owner, hand) = decoded
                .prefix
                .owner_hand_registers()
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let hand_location = query
                .optional_location(ZoneKind::Hand, Some(snapshot.effective_owner))
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let registers = &mut evaluation.continuation.registers.values;
            let len =
                (usize::from(owner.index).max(usize::from(hand.index)) + 1).max(registers.len());
            registers.resize(len, None);
            registers[usize::from(owner.index)] =
                Some(RuntimeValue::Player(snapshot.effective_owner));
            registers[usize::from(hand.index)] = Some(RuntimeValue::Region(hand_location));
        }
    }
    let mut remaining = evaluation.continuation.state.remaining_work;
    for operation in &program.operations[..decoded.start] {
        let work = operation_work(engine.pack.ruleset(), operation)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        remaining = remaining
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    evaluation.continuation.state.remaining_work = remaining;
    evaluation
        .continuation
        .state
        .validated_targets
        .insert(target.index);
    evaluation.continuation.cursor.root_next =
        u32::try_from(decoded.start).map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(())
}

/// Turn-boundary decisions have no stack object and use their own root owner.
pub(in crate::game) fn matches_retained(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> bool {
    let Some(object) = cursor.subject.object_opt() else {
        return false;
    };
    cursor.evaluation.as_ref().is_some_and(|retained| {
        rebuild(engine, object, cursor.decision_player).is_ok_and(|rebuilt| rebuilt == *retained)
    })
}
