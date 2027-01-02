//! Rebuild a pure accepted offer followed by an optional choice in the payer's hand.
//! The choice itself proves acceptance only if declining completes without an
//! effect and the accepted path reaches that exact choice without an effect.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::MagicEngine;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation, ZoneKind};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ScalarChoiceKind;

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Option<ProgramEvaluation> {
    let query = engine.rules_query();
    if !query.is_resolving_object(object) {
        return None;
    }
    let context = super::super::context::Context::load(query, object).ok()?;
    match &context {
        super::super::context::Context::Ability(ability) if ability.captured.is_empty() => {
            let battlefield = engine.location(ZoneKind::Battlefield, None);
            let crate::state::ObjectReference::Live(source) = &ability.source else {
                return None;
            };
            if engine
                .state
                .active_object(*source)
                .is_none_or(|object| object.location != battlefield)
                || !ability.choices.targets().all(|target| match target {
                    crate::state::TargetRef::Object(object) => engine
                        .state
                        .active_object(*object)
                        .is_some_and(|object| object.location == battlefield),
                    crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => false,
                })
            {
                return None;
            }
        }
        super::super::context::Context::Ability(_)
        | super::super::context::Context::Inherent { .. }
        | super::super::context::Context::Spell { .. } => return None,
    }
    if context.controller() != chooser {
        return None;
    }
    let mut evaluation = context.new_evaluation(query).ok()?;
    let (program, report) = engine.pack.verified_program(evaluation.program)?;
    let mut available = report.worst_case_work;
    let mut accepted = false;
    for _ in 0..1024 {
        let operation = evaluation.continuation.next_instruction(program).ok()?;
        if !safe_selection_read(engine, chooser, &evaluation, operation) {
            return None;
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .ok()?;
        if work == 0 {
            return None;
        }
        available = available.checked_sub(work)?;
        let chunk = context.resume(query, object, &mut evaluation, work).ok()?;
        if !safe_resolved_region(engine, chooser, &evaluation, operation) {
            return None;
        }
        if chunk.fizzled || chunk.complete {
            return None;
        }
        if chunk.effects.is_empty() {
            continue;
        }
        let requests =
            super::super::request::evaluated_requests(&chunk.effects, context.controller())?;
        if requests.len() != 1 {
            return None;
        }
        match requests.front()? {
            EvaluationRequest::ValueChoice(request)
                if !accepted
                    && request.player == chooser
                    && request.domain == ScalarChoiceKind::Boolean =>
            {
                let slot = usize::from(request.result);
                if evaluation.continuation.registers.values.get(slot)
                    != Some(&Some(EvaluationValue::PendingChoice(
                        ScalarChoiceKind::Boolean,
                    )))
                {
                    return None;
                }
                let mut declined = evaluation.clone();
                declined.continuation.registers.values[slot] = Some(EvaluationValue::Bool(false));
                if !decline_is_inert(engine, object, &context, program, declined, available) {
                    return None;
                }
                evaluation.continuation.registers.values[slot] = Some(EvaluationValue::Bool(true));
                accepted = true;
            }
            EvaluationRequest::ObjectSelection(request)
                if accepted
                    && request.player == chooser
                    && request.library_owner.is_none()
                    && !request.policy.require_count
                    && !request.policy.ordered
                    && !request.by_chance
                    && !request.search
                    && request.test.is_none()
                    && usize::from(request.count) == request.candidates.len()
                    && !request.candidates.is_empty() =>
            {
                let hand = engine.location(ZoneKind::Hand, Some(chooser));
                if request.candidates.iter().any(|id| {
                    engine
                        .state
                        .active_object(*id)
                        .is_none_or(|card| card.location != hand)
                        || engine.owner(*id) != Some(chooser)
                }) {
                    return None;
                }
                evaluation.requests = requests;
                super::super::request::validate(engine, &evaluation).ok()?;
                return Some(evaluation);
            }
            EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::Vote(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::RegionCardMove(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::Venture(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Draw(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::Discard(_)
            | EvaluationRequest::Discover(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
            | EvaluationRequest::Bidding(_)
            | EvaluationRequest::BoundedPlayerDraws(_)
            | EvaluationRequest::PublicLibraryPiles(_)
            | EvaluationRequest::CounterDistribution(_)
            | EvaluationRequest::StackCopy(_)
            | EvaluationRequest::Retarget(_)
            | EvaluationRequest::CounterChoice(_)
            | EvaluationRequest::SimultaneousSacrifice(_)
            | EvaluationRequest::PlayersObjectSelection(_)
            | EvaluationRequest::PhaseOutSubset(_)
            | EvaluationRequest::SourceChoice(_)
            | EvaluationRequest::Damage(_)
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Scry(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(_) => return None,
        }
    }
    None
}

fn decline_is_inert(
    engine: &MagicEngine,
    object: ObjectId,
    context: &super::super::context::Context<'_>,
    program: &vizier_rules::Program,
    mut evaluation: ProgramEvaluation,
    mut available: u64,
) -> bool {
    for _ in 0..1024 {
        let Ok(operation) = evaluation.continuation.next_instruction(program) else {
            return false;
        };
        if !safe_selection_read(engine, context.controller(), &evaluation, operation) {
            return false;
        }
        let Ok(work) = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
        else {
            return false;
        };
        if work == 0 {
            return false;
        }
        let Some(rest) = available.checked_sub(work) else {
            return false;
        };
        available = rest;
        let Ok(chunk) = context.resume(engine.rules_query(), object, &mut evaluation, work) else {
            return false;
        };
        if !safe_resolved_region(engine, context.controller(), &evaluation, operation) {
            return false;
        }
        if chunk.fizzled || !chunk.effects.is_empty() {
            return false;
        }
        if chunk.complete {
            return true;
        }
    }
    false
}

#[path = "resolution_evaluation_optional_hand_read.rs"]
mod read;
use read::{safe_resolved_region, safe_selection_read};
