//! Recover the progress of connives that a loop over targets makes, without
//! applying their committed draws or costs. The instruction cursor rebuilds
//! every other connive as an ordinary discard.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, IterationAuthority, Operation, QueryKind, SelectorKind};

#[derive(Clone, Copy)]
enum Boundary<'a> {
    Recover(&'a ProgramEvaluation),
    Discard { occurrence: u32, chooser: PlayerId },
    Subset { chooser: PlayerId },
}

/// Whether a loop over objects holds a connive. The instruction cursor has no
/// position in such a loop. Work is linear in the program.
pub(in crate::game) fn looped(program: &vizier_rules::Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(operation, Operation::ForEach { operations, .. }
        if operations.iter().any(|inner| matches!(
            inner,
            Operation::ApplyAction { kind: ActionKind::Connive, .. }
        )))
    })
}

pub(in crate::game) fn recover(
    engine: &MagicEngine,
    object: ObjectId,
    retained: &ProgramEvaluation,
) -> Result<u32, EngineFault> {
    walk(engine, object, Boundary::Recover(retained)).map(|(occurrence, _)| occurrence)
}

pub(in crate::game) fn rebuild_discard(
    engine: &MagicEngine,
    object: ObjectId,
    occurrence: u32,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    walk(
        engine,
        object,
        Boundary::Discard {
            occurrence,
            chooser,
        },
    )
    .map(|(_, evaluation)| evaluation)
}

pub(in crate::game) fn rebuild_subset(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    walk(engine, object, Boundary::Subset { chooser }).map(|(_, evaluation)| evaluation)
}

fn walk(
    engine: &MagicEngine,
    object: ObjectId,
    boundary: Boundary<'_>,
) -> Result<(u32, ProgramEvaluation), EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    // Only the discards of a loop come here; the instruction cursor owns all
    // the others, so no state has two rebuilds.
    let subset = matches!(boundary, Boundary::Subset { .. });
    if !(subset || looped(program)) || !program.operations.iter().all(permitted) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut occurrence = 0;
    // Bound the dry traversal independently, while admitting the pinned
    // compiler's maximum 1024 one-card connives and its final subset action.
    let mut available = report.worst_case_work.min(1_100_000);
    for _ in 0..(4 * usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 32) {
        let before_work = evaluation.continuation.state.remaining_work;
        // Resume through the production interpreter's frame unwinding. A
        // peek at the current block cannot identify its next iteration.
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, available)?;
        let charged = before_work
            .checked_sub(evaluation.continuation.state.remaining_work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        available = available
            .checked_sub(charged)
            .ok_or(EngineFault::ProgramEvaluation)?;
        if chunk.fizzled
            || chunk.complete
            || evaluation.continuation.cursor.complete
            || matches!(
                chunk.stop,
                crate::game::evaluator::sequence::Stop::Work { .. }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if chunk.effects.is_empty() {
            continue;
        }
        let mut requests = super::request::evaluated_requests(&chunk.effects, context.controller())
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        // The current graph already contains each earlier draw, discard and
        // counter. Only the current typed request is reconstructed here.
        if matches!(requests.front(), Some(EvaluationRequest::Draw(_))) {
            requests.pop_front();
        }
        evaluation.requests = requests;
        super::request::validate(engine, &evaluation)?;
        match evaluation.requests.front() {
            Some(EvaluationRequest::ConniveDiscard(request)) => {
                let selected = match boundary {
                    Boundary::Recover(retained) => *retained == evaluation,
                    Boundary::Discard {
                        occurrence: wanted,
                        chooser,
                    } => wanted == occurrence && chooser == request.player,
                    Boundary::Subset { .. } => false,
                };
                if selected {
                    return Ok((occurrence, evaluation));
                }
                occurrence += 1;
                if occurrence > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                evaluation.requests.clear();
            }
            Some(EvaluationRequest::PhaseOutSubset(request)) => {
                return match boundary {
                    Boundary::Subset { chooser } if chooser == request.player => {
                        Ok((occurrence, evaluation))
                    }
                    Boundary::Recover(_) | Boundary::Discard { .. } | Boundary::Subset { .. } => {
                        Err(EngineFault::InvalidInFlightCursor)
                    }
                };
            }
            None
            | Some(
                EvaluationRequest::ObjectSelection(_)
                | EvaluationRequest::Discover(_)
                | EvaluationRequest::Bidding(_)
                | EvaluationRequest::BoundedPlayerDraws(_)
                | EvaluationRequest::PublicLibraryPiles(_)
                | EvaluationRequest::CounterDistribution(_)
                | EvaluationRequest::StackCopy(_)
                | EvaluationRequest::Retarget(_)
                | EvaluationRequest::CounterChoice(_)
                | EvaluationRequest::SimultaneousSacrifice(_)
                | EvaluationRequest::PlayersObjectSelection(_)
                | EvaluationRequest::EntryDevour(_)
                | EvaluationRequest::EntryInteger(_)
                | EvaluationRequest::BasicLandSearch(_)
                | EvaluationRequest::RegionCardMove(_)
                | EvaluationRequest::PerformBlight(_)
                | EvaluationRequest::CloakSubset(_)
                | EvaluationRequest::Populate(_)
                | EvaluationRequest::Proliferate(_)
                | EvaluationRequest::OutsideCard(_)
                | EvaluationRequest::ManaPayment(_)
                | EvaluationRequest::CounterPayment(_)
                | EvaluationRequest::DrawCast(_)
                | EvaluationRequest::ResourcePayment(_)
                | EvaluationRequest::Venture(_)
                | EvaluationRequest::AttackingCopies(_)
                | EvaluationRequest::ValueChoice(_)
                | EvaluationRequest::AdjustExistingCounters(_)
                | EvaluationRequest::Draw(_)
                | EvaluationRequest::MiracleReveal { .. }
                | EvaluationRequest::Discard(_)
                | EvaluationRequest::ConniveCounter(_)
                | EvaluationRequest::SourceChoice(_)
                | EvaluationRequest::Damage(_)
                | EvaluationRequest::CoordinatedLandSelection(_)
                | EvaluationRequest::LibraryTopChoice(_)
                | EvaluationRequest::Scry(_)
                | EvaluationRequest::Clash(_)
                | EvaluationRequest::Vote(_)
                | EvaluationRequest::CalledCoinSeries(_)
                | EvaluationRequest::LibraryMillWalk(_)
                | EvaluationRequest::ObjectCoinFlips(_)
                | EvaluationRequest::RandomHandLife(_),
            ) => {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

// Only public target selection and controller reads can affect the occurrence
// sequence. No private query, branch, random draw or result-bearing mutation
// may be replayed to guess a continuation from its final battlefield state.
fn permitted(operation: &Operation) -> bool {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::LoadCapture { .. }
        | Operation::ValidateTarget { .. }
        | Operation::AsTarget { .. }
        | Operation::Capture { .. }
        | Operation::Return
        | Operation::Query {
            kind: QueryKind::TargetController | QueryKind::Controller | QueryKind::ObjectAsTarget,
            ..
        }
        | Operation::Select {
            selector: SelectorKind::LegalTargets,
            ..
        }
        | Operation::ApplyAction {
            kind: ActionKind::Connive | ActionKind::SubsetPhaseOut,
            ..
        } => true,
        Operation::ForEach {
            authority: IterationAuthority::FiniteCollection,
            operations,
            ..
        } => operations.iter().all(permitted),
        Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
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
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::Fail { .. } => false,
    }
}
