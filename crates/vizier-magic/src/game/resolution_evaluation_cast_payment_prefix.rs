//! Recover a captured-payment discard without repeating its committed draw.
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, IntegerComparison, Operation, Program, ProposalKind, ValueType};

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    if !draw_then_captured_discard(program) {
        return None;
    }
    Some(rebuild(
        engine,
        object,
        chooser.unwrap_or(context.controller()),
    ))
}

fn draw_then_captured_discard(program: &Program) -> bool {
    let [paid, player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs: discard,
            continuation_slot: Some(_),
            item_bound,
        },
    ] = else_operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty()
        && paid.value_type == ValueType::Int
        && player.value_type == ValueType::Player
        && *count > 0
        && *minimum > 0
        && draw.as_slice() == [*player, *amount]
        && left == paid
        && right == threshold
        && condition == holds
        && then_operations.is_empty()
        && discard.as_slice() == [*player, *player]
        && *item_bound == vizier_rules::MAXIMUM_BOUNDED_ITEMS
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(query, object)?;
    if context.controller() != chooser {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    // The closed shape has no mutable query or result-bearing effect. The
    // payment parameter is bound by the ordinary trigger capture schema.
    // Dry proposals preserve the original cursor and work without drawing again.
    for _ in 0..16 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(requests) = super::request::evaluated_requests(&chunk.effects, chooser)
            && matches!(requests.front(), Some(EvaluationRequest::Discard(request))
                if requests.len() == 1 && request.player == chooser && request.chooser == chooser && request.count == 1)
        {
            evaluation.requests = requests;
            return Ok(evaluation);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}
