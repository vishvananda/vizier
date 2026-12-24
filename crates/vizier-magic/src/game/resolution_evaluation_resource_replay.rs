//! Replay only pure resource selectors and payment instructions. The rebuild
//! driver stops at each payment and refuses every other evaluated effect.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    ProposalKind, QueryKind, RegionKind, SelectorKind,
};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, MagicState, ProgramEvaluation};

/// Rebuild a resource phase by executing the admitted typed sequence without
/// staging its already committed payments. No interpreter cursor is imported.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    ordinal: u16,
) -> Result<ProgramEvaluation, EngineFault> {
    replay_prefix(engine, object, |index, evaluation| {
        (index == ordinal).then(|| evaluation.clone())
    })
}

fn replay_prefix<T>(
    engine: &MagicEngine,
    object: ObjectId,
    mut find: impl FnMut(u16, &ProgramEvaluation) -> Option<T>,
) -> Result<T, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !resource_sequence(&program.operations) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut completed = 0u16;
    for _ in 0..16_384 {
        if let Some(EvaluationRequest::ResourcePayment(_)) = evaluation.requests.front() {
            if let Some(matched) = find(completed, &evaluation) {
                super::super::request::validate(engine, &evaluation)?;
                return Ok(matched);
            }
            evaluation.requests.pop_front();
            completed = completed
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        // The production interpreter advances completed loop frames and stops
        // at the next effect; its normal instruction work remains charged.
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, 16_384)?;
        if chunk.fizzled || chunk.complete {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if !chunk.effects.is_empty() {
            let requests =
                super::super::request::evaluated_requests(&chunk.effects, context.controller())
                    .ok_or(EngineFault::InvalidInFlightCursor)?;
            if requests.len() != 1
                || !matches!(
                    requests.front(),
                    Some(EvaluationRequest::ResourcePayment(_))
                )
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests = requests;
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

pub(in crate::game) fn ordinal(
    engine: &MagicEngine,
    object: ObjectId,
    expected: &ProgramEvaluation,
) -> Result<u16, EngineFault> {
    replay_prefix(engine, object, |index, evaluation| {
        (index < MAXIMUM_BOUNDED_ITEMS && evaluation == expected).then_some(index)
    })
}

/// Use the surviving roster when suspending a resource sequence. Replay
/// proves the same phase and inputs after filtering departures, without
/// applying any earlier payment. The published cursor then has the exact
/// remaining interpreter fuel derived by an independent recipient root.
pub(in crate::game::resolution_evaluation) fn refresh_departed_players(
    engine: &mut MagicEngine,
    state: MagicState,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
) {
    if !matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::ResourcePayment(_))
    ) {
        return;
    }
    let query = engine.query_environment().query(&state);
    let playing = |player| query.player_is_playing(player);
    if !evaluation.continuation.registers.values.iter().flatten().any(|value| {
        matches!(value, EvaluationValue::PlayerSet(players) if players.iter().any(|player| !playing(*player)))
    }) {
        return;
    }
    let mut surviving = evaluation.clone();
    let continuation = &mut surviving.continuation;
    for value in continuation.registers.values.iter_mut().flatten() {
        if let EvaluationValue::PlayerSet(players) = value {
            players.retain(|player| playing(*player));
        }
    }
    for iteration in continuation
        .cursor
        .frames
        .iter_mut()
        .filter_map(|frame| frame.iteration.as_mut())
    {
        let live = |value: &EvaluationValue| !matches!(value, EvaluationValue::Player(player) if !playing(*player));
        iteration.next = iteration
            .values
            .iter()
            .take(iteration.next as usize)
            .map(|value| u32::from(live(value)))
            .sum();
        iteration.values.retain(live);
    }
    let remaining = surviving.continuation.state.remaining_work;
    let rebased = engine.query_staged_state(state, |view| {
        replay_prefix(view, object, |_, candidate| {
            let available = candidate.continuation.state.remaining_work;
            surviving.continuation.state.remaining_work = available;
            (available >= remaining && candidate == &surviving).then(|| candidate.clone())
        })
    });
    if let Ok(rebased) = rebased {
        *evaluation = rebased;
    }
}

fn resource_sequence(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstSubtype { .. }
        | Operation::Return
        | Operation::ApplyAction {
            kind: ActionKind::PayResourceOrLoseLife,
            continuation_slot: Some(_),
            item_bound: 1 | 3,
            ..
        } => true,
        Operation::Query { kind, .. } => matches!(
            kind,
            QueryKind::PlayersAreOpponents | QueryKind::ObjectSetSize
        ),
        Operation::ResolveRegion { kind, owner, .. } => {
            *kind == RegionKind::Battlefield && owner.is_none()
        }
        Operation::Select {
            selector, maximum, ..
        } => {
            *maximum == MAXIMUM_BOUNDED_ITEMS
                && matches!(
                    selector,
                    SelectorKind::PlayersInTurnOrder
                        | SelectorKind::ObjectsInRegion
                        | SelectorKind::ObjectsInSetControlledByPlayer
                        | SelectorKind::ObjectsInSetWithSubtype
                )
        }
        Operation::CompareInt { comparison, .. } => *comparison == IntegerComparison::GreaterThan,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => resource_sequence(then_operations) && resource_sequence(else_operations),
        Operation::ForEach {
            maximum,
            authority,
            operations,
            ..
        } => {
            *maximum == MAXIMUM_BOUNDED_ITEMS
                && *authority == IterationAuthority::FiniteCollection
                && resource_sequence(operations)
        }
        // A conditional gain is an admitted suffix, never a replayed payment:
        // rebuild refuses its evaluated LifeChange request before staging it.
        Operation::ProposeEvent { kind, .. } => *kind == ProposalKind::LifeChange,
        Operation::ApplyAction { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::LoadCapture { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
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
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::Fail { .. } => false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{Register, ValueType};
    pub(crate) fn resource_replay_refuses_other_side_effects() {
        assert!(!resource_sequence(&[Operation::NativeCall {
            operation_id: 1,
            inputs: Vec::new(),
            output: None,
            item_bound: 1
        }]));
        assert!(!resource_sequence(&[Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: Vec::new()
        }]));
        let player = Register::new(0, ValueType::Player);
        assert!(resource_sequence(&[Operation::Query {
            out: Register::new(1, ValueType::Bool),
            kind: QueryKind::PlayersAreOpponents,
            inputs: vec![player, player]
        }]));
    }
}
