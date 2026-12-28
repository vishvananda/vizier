//! Rebuild a trailing surveil after an output-free, fully committed prefix.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, Program, ProposalKind, Register};

fn shape(program: &Program) -> Option<(usize, Register)> {
    let (primary, _) = vizier_content_magic::split_trailing_surveil(program)?;
    let start = primary.operations.len().checked_sub(1)?;
    let Operation::ResolveRegion {
        owner: Some(controller),
        ..
    } = program.operations[start]
    else {
        return None;
    };
    primary.operations[..start]
        .iter()
        .all(|op| permitted(op, controller))
        .then_some((start, controller))
}

fn permitted(operation: &Operation, controller: Register) -> bool {
    match operation {
        Operation::Query { out, .. } => *out != controller,
        Operation::ForEach {
            operations,
            maximum,
            item,
            ..
        } => {
            *item != controller
                && *maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
                && operations.iter().all(|op| permitted(op, controller))
        }
        Operation::ApplyAction {
            kind:
                ActionKind::CreateContinuousEffect
                | ActionKind::CounterStackObject
                | ActionKind::CounterStackObjectTo
                | ActionKind::RelocateObject
                | ActionKind::DestroyObject,
            continuation_slot: None,
            ..
        }
        | Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        }
        | Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::AsTarget { .. }
        | Operation::ValidateTarget { .. }
        | Operation::Capture { .. } => true,
        Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Choose { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::If { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. } => false,
    }
}

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::super::context::Context::load(engine.rules_query(), object).ok()?;
    let mut evaluation = context.new_evaluation(engine.rules_query()).ok()?;
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let (start, _) = shape(program)?;
    Some((|| {
        if chooser != Some(context.controller()) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        // Only the controller parameter is read by this suffix. All prefix
        // registers and captures are dead; no prefix query or effect is replayed.
        evaluation.continuation.cursor.root_next =
            u32::try_from(start).map_err(|_| EngineFault::ProgramEvaluation)?;
        evaluation.continuation.state.remaining_work = program.operations[start..]
            .iter()
            .try_fold(0_u64, |total, op| {
                total.checked_add(
                    crate::game::evaluator::operation_work(engine.pack.ruleset(), op).ok()?,
                )
            })
            .ok_or(EngineFault::ProgramEvaluation)?;
        for _ in start..program.operations.len() - 1 {
            let work = evaluation
                .continuation
                .next_operation_work(engine.pack.ruleset(), program)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
            if chunk.fizzled || chunk.complete {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            if let Some(requests) =
                super::super::request::evaluated_requests(&chunk.effects, context.controller())
            {
                if !matches!(requests.front(), Some(EvaluationRequest::Scry(_)))
                    || requests.len() != 1
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                evaluation.requests = requests;
                super::super::request::validate(engine, &evaluation)?;
                return Ok(evaluation);
            }
        }
        Err(EngineFault::InvalidInFlightCursor)
    })())
}

pub(super) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    let Some((_, controller)) = shape(program) else {
        return false;
    };
    let pending = program.operations.len() - 1;
    if left.program != right.program
        || left.continuation.cursor.root_next as usize != pending
        || right.continuation.cursor.root_next as usize != pending
        || !matches!(left.requests.front(), Some(EvaluationRequest::Scry(_)))
    {
        return false;
    }
    let Ok(required) =
        crate::game::evaluator::operation_work(engine.pack.ruleset(), &program.operations[pending])
    else {
        return false;
    };
    if left.continuation.state.remaining_work < required
        || right.continuation.state.remaining_work < required
    {
        return false;
    }
    // The exact tail defines its three temporaries immediately before reading
    // them. At the current boundary only these and the controller remain live.
    let Operation::ResolveRegion { out: library, .. } = &program.operations[pending - 5] else {
        return false;
    };
    let Operation::ResolveRegion { out: graveyard, .. } = &program.operations[pending - 4] else {
        return false;
    };
    let Operation::ConstInt { out: count, .. } = &program.operations[pending - 3] else {
        return false;
    };
    let live = [
        controller.index,
        library.index,
        graveyard.index,
        count.index,
    ];
    let canonical = |value: &ProgramEvaluation| {
        let mut value = value.clone();
        for (index, slot) in value.continuation.registers.values.iter_mut().enumerate() {
            if !live.iter().any(|r| usize::from(*r) == index) {
                *slot = None;
            }
        }
        value
            .continuation
            .state
            .invalid_registers
            .retain(|r| live.contains(r));
        value.continuation.state.validated_targets.clear();
        value.continuation.state.captures.clear();
        value.continuation.state.invalid_captures.clear();
        value.continuation.state.remaining_work = required;
        value
    };
    canonical(left) == canonical(right)
}
