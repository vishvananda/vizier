//! Recover a public completed departure before a library-window decision.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::evaluator::{CoreActionEffect, DestroySelection, ProgramEffect, sequence::Mode};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluatedProposal, EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind};

#[path = "resolution_evaluation_relocation_queries.rs"]
mod queries;

pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Result<ProgramEvaluation, EngineFault> {
    run(engine, object, chooser, None)
}

pub(super) fn rebuild_populate(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    run(engine, object, Some(chooser), Some(remaining))
}

fn run(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    populate: Option<i64>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    let super::context::Context::Spell {
        spell, definition, ..
    } = &context
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let definition = engine
        .pack
        .catalog()
        .ability(*definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let mut evaluation = context.new_evaluation(query)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if program.operations.len() > 1024 || !program.operations.iter().all(permitted) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let inputs =
        super::context::spell_queries(query, definition, spell, context.source(query, object)?);
    let destruction = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            }
        )
    });
    let queries = queries::Queries::new(engine, &inputs, destruction || populate.is_some())?;
    let mut returned = false;
    let mut available = 16_384u64;
    for _ in 0..program.operations.len() {
        let before = evaluation.continuation.cursor.root_next;
        let operation = program
            .operations
            .get(before as usize)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        // This adapter only supplies the exact public pre-departure target and
        // its immutable owner. No planner, mutation or replacement is replayed.
        let chunk = evaluation
            .continuation
            .resume(
                &queries,
                engine.pack.ruleset(),
                program,
                Mode::SliceUntilEffect { work },
            )
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let cursor = &evaluation.continuation.cursor;
        if chunk.complete
            || chunk.fizzled
            || cursor.complete
            || !cursor.frames.is_empty()
            || cursor.root_next != before + 1
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RelocateObject,
                ..
            }
        ) {
            let [ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(movement))] =
                chunk.effects.as_slice()
            else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if returned
                || movement.enters_tapped
                || !queries.matches_return(&movement.target)
                || movement.controller != context.controller()
                || movement.destination
                    != if populate.is_some() {
                        engine.location(crate::state::ZoneKind::Exile, None)
                    } else {
                        queries.destination()
                    }
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            returned = true;
        } else if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Populate,
                ..
            }
        ) {
            let mut requests =
                super::request::evaluated_requests(&chunk.effects, context.controller())
                    .ok_or(EngineFault::InvalidInFlightCursor)?;
            let Some(EvaluationRequest::Populate(request)) = requests.front_mut() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            let remaining = populate.ok_or(EngineFault::InvalidInFlightCursor)?;
            if !returned
                || Some(request.controller) != chooser
                || remaining <= 0
                || remaining > request.remaining
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.remaining = remaining;
            if requests.len() != 1 {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        } else if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            }
        ) {
            let [
                ProgramEffect::Destroy {
                    selection: DestroySelection::Target(target),
                    ..
                },
            ] = chunk.effects.as_slice()
            else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if returned || !queries.matches_return(target) {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            // Its destruction (including prevention or replacement) has already
            // committed. Rebuild only the evaluator registers, never the plan.
            returned = true;
        } else if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                ..
            }
        ) {
            let [
                ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop {
                    player,
                    viewer,
                    count,
                }),
            ] = chunk.effects.as_slice()
            else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if !returned || *player != context.controller() || *viewer != *player || *count == 0 {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        } else if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            }
        ) {
            let requests = super::request::evaluated_requests(&chunk.effects, context.controller())
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let Some(EvaluationRequest::Scry(request)) = requests.front() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if !returned || requests.len() != 1 || Some(request.player) != chooser {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        } else if !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

fn permitted(operation: &Operation) -> bool {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ValidateTarget { .. }
        | Operation::Return
        | Operation::Query {
            kind: QueryKind::Owner,
            ..
        }
        | Operation::ResolveRegion {
            kind: RegionKind::Hand | RegionKind::Library | RegionKind::Graveyard | RegionKind::Exile,
            ..
        }
        | Operation::ApplyAction {
            kind:
                ActionKind::RelocateObject
                | ActionKind::DestroyObject
                | ActionKind::ReorderRegionTop
                | ActionKind::InspectLibraryTop
                | ActionKind::Populate,
            ..
        } => true,
        Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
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
        | Operation::AsTarget { .. }
        | Operation::Capture { .. }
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
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::Fail { .. } => false,
    }
}
