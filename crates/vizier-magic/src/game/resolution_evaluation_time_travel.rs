//! Rebuild a public counter-batch decision from choices in its uncommitted batch.
//! Earlier repetitions are already present in the recipient's public counters.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::EngineFault;
use crate::state::{
    DecisionValue, EvaluatedProposal, EvaluationRequest, EvaluationValue, ProgramEvaluation,
};
use crate::{MagicEngine, SemanticTimeTravelProgress};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Operation, ScalarChoiceKind};

fn request(
    evaluation: &ProgramEvaluation,
) -> Result<crate::state::ValueChoiceInstruction, EngineFault> {
    match evaluation.requests.front() {
        Some(EvaluationRequest::ValueChoice(request))
            if evaluation.requests.len() == 1 && request.domain == ScalarChoiceKind::Boolean =>
        {
            Ok(*request)
        }
        Some(
            EvaluationRequest::CloakSubset(..)
            | EvaluationRequest::Vote(..)
            | EvaluationRequest::AttackingCopies(..)
            | EvaluationRequest::OutsideCard(..)
            | EvaluationRequest::Clash(..)
            | EvaluationRequest::ManaPayment(..)
            | EvaluationRequest::CounterPayment(..)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::EntryDevour(..)
            | EvaluationRequest::EntryInteger(..)
            | EvaluationRequest::BasicLandSearch(..)
            | EvaluationRequest::RegionCardMove(..)
            | EvaluationRequest::PerformBlight(..)
            | EvaluationRequest::Populate(..)
            | EvaluationRequest::Proliferate(..)
            | EvaluationRequest::Venture(..)
            | EvaluationRequest::ResourcePayment(..)
            | EvaluationRequest::ValueChoice(..)
            | EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::BoundedPlayerDraws(_)
            | EvaluationRequest::PublicLibraryPiles(_)
            | EvaluationRequest::CounterDistribution(_)
            | EvaluationRequest::StackCopy(_)
            | EvaluationRequest::CounterChoice(_)
            | EvaluationRequest::SimultaneousSacrifice(_)
            | EvaluationRequest::PlayersObjectSelection(_)
            | EvaluationRequest::Draw(..)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::DrawCast(..)
            | EvaluationRequest::Discard(..)
            | EvaluationRequest::Discover(..)
            | EvaluationRequest::ConniveDiscard(..)
            | EvaluationRequest::ConniveCounter(..)
            | EvaluationRequest::PhaseOutSubset(..)
            | EvaluationRequest::SourceChoice(..)
            | EvaluationRequest::Damage(..)
            | EvaluationRequest::CoordinatedLandSelection(..)
            | EvaluationRequest::LibraryTopChoice(..)
            | EvaluationRequest::Scry(..)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(..),
        )
        | None => Err(EngineFault::InvalidInFlightCursor),
    }
}

fn base(result: u16) -> Result<u16, EngineFault> {
    match result {
        23 | 24 => Ok(20),
        33 | 34 => Ok(30),
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}

pub(in crate::game) fn recover(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    retained: &ProgramEvaluation,
) -> Result<SemanticTimeTravelProgress, EngineFault> {
    let pending = request(retained)?;
    if retained.continuation.state.remaining_work
        < future_work(engine, retained).ok_or(EngineFault::ProgramEvaluation)?
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    let (program, _) = engine
        .pack
        .verified_program(retained.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let first_batch = 4 + u32::try_from(vizier_content_magic::time_travel::controller_prefix(
        program,
    ))
    .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    let repetition = retained
        .continuation
        .cursor
        .root_next
        .checked_sub(first_batch)
        .and_then(|n| u16::try_from(n).ok())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let progress = SemanticTimeTravelProgress {
        repetition,
        prior: vec![],
    };
    let mut rebuilt = start(engine, object, &progress)?;
    let Some(crate::state::EvaluationGroup::Simultaneous { effects, .. }) = retained
        .continuation
        .cursor
        .frames
        .first()
        .and_then(|f| f.group.as_ref())
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut progress = progress;
    for _ in 0..usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 2 {
        advance(engine, object, chooser, &mut rebuilt)?;
        if rebuilt.continuation.cursor == retained.continuation.cursor {
            let mut actual = retained.clone();
            normalize(engine, &mut rebuilt)?;
            normalize(engine, &mut actual)?;
            if rebuilt != actual {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            return Ok(progress);
        }
        let current = request(&rebuilt)?;
        let current_base = base(current.result)?;
        let Some(Some(EvaluationValue::Target(target))) = rebuilt
            .continuation
            .registers
            .values
            .get(usize::from(current_base))
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let amount = effects.iter().find_map(|effect| match effect {
            EvaluatedProposal::CounterChange {
                target: other,
                amount,
                ..
            } if other == target => Some(*amount),
            EvaluatedProposal::CounterChange { .. }
            | EvaluatedProposal::CounterChangeBatch { .. }
            | EvaluatedProposal::Damage { .. }
            | EvaluatedProposal::DamageBatch { .. }
            | EvaluatedProposal::Draw { .. }
            | EvaluatedProposal::LifeChange { .. }
            | EvaluatedProposal::CreateToken(_)
            | EvaluatedProposal::CopyTokens(_)
            | EvaluatedProposal::LoseGame(_)
            | EvaluatedProposal::ZoneMove(_)
            | EvaluatedProposal::ZoneMoveBatch { .. } => None,
        });
        let pending_target = retained
            .continuation
            .registers
            .values
            .get(usize::from(base(pending.result)?));
        let answer = if current.result == current_base + 3 {
            amount.is_some()
                || (pending.result == current_base + 4
                    && pending_target == Some(&Some(EvaluationValue::Target(target.clone()))))
        } else {
            amount.ok_or(EngineFault::InvalidInFlightCursor)? > 0
        };
        progress.prior.push(answer);
        answer_request(&mut rebuilt, current.result, answer);
    }
    Err(EngineFault::InvalidInFlightCursor)
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    progress: &SemanticTimeTravelProgress,
) -> Result<ProgramEvaluation, EngineFault> {
    if progress.prior.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 2 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = start(engine, object, progress)?;
    for answer in &progress.prior {
        advance(engine, object, chooser, &mut evaluation)?;
        let current = request(&evaluation)?;
        answer_request(&mut evaluation, current.result, *answer);
    }
    advance(engine, object, chooser, &mut evaluation)?;
    Ok(evaluation)
}

fn start(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &SemanticTimeTravelProgress,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let times = vizier_content_magic::time_travel::repetitions(program)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if progress.repetition >= times {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation.continuation.registers.values[1] =
        Some(EvaluationValue::DecisionOptions(ScalarChoiceKind::Boolean));
    evaluation.continuation.registers.values[2] = Some(EvaluationValue::Int(
        vizier_content_magic::CounterKind::Time.runtime_tag(),
    ));
    evaluation.continuation.registers.values[3] = Some(EvaluationValue::Int(1));
    let prefix = vizier_content_magic::time_travel::controller_prefix(program);
    // The resumed cursor skips the controller capture, so record it here.
    if prefix == 1
        && let Some(Operation::Capture { capture_tag, value }) = program.operations.first()
    {
        let controller = evaluation
            .continuation
            .registers
            .values
            .get(usize::from(value.index))
            .cloned()
            .flatten()
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        evaluation
            .continuation
            .state
            .captures
            .insert(*capture_tag, controller);
    }
    evaluation.continuation.cursor.root_next = u32::try_from(prefix + 3)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?
        + u32::from(progress.repetition);
    Ok(evaluation)
}

fn advance(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let chunk = context.resume(engine.rules_query(), object, evaluation, 1_000_000)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation.requests = super::request::evaluated_requests(&chunk.effects, chooser)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if request(evaluation)?.player != chooser {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn answer_request(evaluation: &mut ProgramEvaluation, result: u16, answer: bool) {
    evaluation.continuation.registers.values[usize::from(result)] =
        Some(DecisionValue::Bool(answer).evaluation_value());
    evaluation.requests.clear();
}

fn normalize(engine: &MagicEngine, evaluation: &mut ProgramEvaluation) -> Result<(), EngineFault> {
    let request = request(evaluation)?;
    let mut live =
        std::collections::BTreeSet::from([0, 1, 2, 3, base(request.result)?, request.result]);
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    for frame in &evaluation.continuation.cursor.frames {
        let (step, parent) = frame
            .path
            .split_last()
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let block = crate::game::evaluator::sequence::block_at(&program.operations, parent)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        match block.get(step.instruction as usize) {
            Some(Operation::If { condition, .. }) => {
                live.insert(condition.index);
            }
            Some(Operation::ForEach { item, .. }) => {
                live.insert(item.index);
            }
            Some(
                Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstDuration { .. }
                | Operation::ConstScheduleBoundary { .. }
                | Operation::ConstVoteDomain { .. }
                | Operation::ConstEntryValueDomain { .. }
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
                | Operation::ValidateTarget { .. }
                | Operation::CalculateCost { .. }
                | Operation::PayCost { .. }
                | Operation::ChooseOutsideCard { .. }
                | Operation::Choose { .. }
                | Operation::Capture { .. }
                | Operation::CheckedSubtractFloorZero { .. }
                | Operation::CheckedAdd { .. }
                | Operation::CheckedSubtract { .. }
                | Operation::CompareInt { .. }
                | Operation::CheckedDivide { .. }
                | Operation::CheckedNegate { .. }
                | Operation::IntegerFunction { .. }
                | Operation::CheckedMultiply { .. }
                | Operation::AsTarget { .. }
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
                | Operation::Simultaneous { .. }
                | Operation::Return
                | Operation::Fail { .. },
            )
            | None => {}
        }
    }
    for (index, value) in evaluation
        .continuation
        .registers
        .values
        .iter_mut()
        .enumerate()
    {
        if !live.contains(&u16::try_from(index).map_err(|_| EngineFault::InvalidInFlightCursor)?) {
            *value = None;
        }
    }
    while evaluation.continuation.registers.values.last() == Some(&None) {
        evaluation.continuation.registers.values.pop();
    }
    evaluation.continuation.state.remaining_work = 0;
    Ok(())
}

fn future_work(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> Option<u64> {
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    vizier_engine::continuation_work::remaining(
        &evaluation.continuation.cursor,
        &program.operations,
        |path| crate::game::evaluator::sequence::block_at(&program.operations, path).ok(),
        |block| block_work(engine.pack.ruleset(), block),
        |iteration| {
            u64::try_from(
                iteration
                    .values
                    .len()
                    .checked_sub(usize::try_from(iteration.next).ok()?)?,
            )
            .ok()
        },
    )
}

fn block_work(ruleset: &vizier_rules::Ruleset, operations: &[Operation]) -> Option<u64> {
    operations.iter().try_fold(0_u64, |sum, operation| {
        let base = crate::game::evaluator::operation_work(ruleset, operation).ok()?;
        let nested = match operation {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => block_work(ruleset, then_operations)?.max(block_work(ruleset, else_operations)?),
            Operation::ForEach {
                maximum,
                operations,
                ..
            } => block_work(ruleset, operations)?.checked_mul(u64::from(*maximum))?,
            Operation::Simultaneous { operations, .. } => block_work(ruleset, operations)?,
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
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
            | Operation::ValidateTarget { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::Choose { .. }
            | Operation::Capture { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::AsTarget { .. }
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
            | Operation::Return
            | Operation::Fail { .. } => 0,
        };
        sum.checked_add(base)?.checked_add(nested)
    })
}
