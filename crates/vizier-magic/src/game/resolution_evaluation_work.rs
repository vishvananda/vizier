//! Persist interpreter progress in the existing private command transaction.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::query::RulesQuery;
use vizier_core::{Hash256, ObjectId};
use vizier_rules::Operation;

use super::{Preparation, Prepared, library_mill, object_coins, prepare};
use crate::game::command::{InitialPlan, ResolutionDecision, faulted};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::{
    BoundaryGameFrame, BoundaryWork, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingWork,
};
use crate::state::{
    BoundaryStage, CauseRef, EvaluationWork, ObjectReference, ProgramEvaluation, RulesSource,
};

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    evaluation: ProgramEvaluation,
    initial: InitialPlan,
    initial_work: (u64, u64),
    credit: u64,
) -> MagicOutcome {
    let (initial_remaining_work, initial_clash_replenished_work) = initial_work;
    // An answer continues the command that asked. A departure is a command
    // of its own, and it owns the work that it starts.
    let meta = engine
        .in_flight
        .as_ref()
        .filter(|cursor| {
            matches!(&cursor.stage, InFlightStage::ValueChoice { .. })
                && cursor.matches_resume_meta(meta)
        })
        .map_or(meta, |cursor| cursor.meta);
    let remaining = match super::modal::remaining_work(engine.rules_query(), object, &evaluation) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let Some(completed_iterations) = super::clash_work::charged(
        initial_remaining_work,
        initial_clash_replenished_work,
        remaining,
        evaluation.clash_replenished_work,
    )
    .and_then(|work| work.checked_add(object_coins::charged(&evaluation)))
    .and_then(|work| work.checked_add(library_mill::charged(&evaluation))) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let mut retained = EvaluationWork {
        object,
        evaluation,
        initial_remaining_work,
        initial_clash_replenished_work,
        credit,
        last_decision_revision: engine
            .in_flight
            .as_ref()
            .map(|cursor| cursor.decision_revision),
        resume_hash: Hash256::ZERO,
    };
    retained.resume_hash = retained.calculate_hash();
    // A resolution that asked before cannot begin again after an owner's
    // answer.
    let retained_revision = retained.last_decision_revision;
    let mut work = BoundaryWork {
        meta,
        working_state: engine.state.clone(),
        events: Vec::new(),
        observed_triggers: Vec::new(),
        observed_through: None,
        frame: BoundaryGameFrame {
            address: engine.state.active_flow_address(),
            turn_start: None,
            priority_holder: None,
        },
        parent: None,
        stage: BoundaryStage::Evaluation,
        completed_iterations,
        completed_slices: 1,
        work_budget: engine.work_budget,
        evaluation: Some(retained),
    };
    if retained_revision.is_none() {
        match crate::game::commander_redirect::ask_in_work(engine, meta, object, &initial) {
            Ok(Some(outcome)) => return outcome,
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    if let Err(error) = append_slice(engine, &mut work, object, initial) {
        return faulted(error);
    }
    engine.in_flight = None;
    yield_work(engine, work)
}

/// Add the mutations of one slice. The slice that finishes a spell moves it
/// as any other commit does: only once, and with the shuffle of a spell that
/// shuffles itself in (rules 608.2n and 720.3d).
fn append_slice(
    engine: &MagicEngine,
    work: &mut BoundaryWork,
    object: ObjectId,
    mut initial: InitialPlan,
) -> Result<(), EngineFault> {
    let source = RulesSource::Object(ObjectReference::Live(object));
    crate::game::spell_exit::keep_first_departure(&source, &mut initial);
    crate::game::spell_exit::add_shuffle(engine.rules_query(), &source, &mut initial)?;
    engine.append_evaluation_initial(work, source, initial)
}

pub(in crate::game) fn resume(engine: &mut MagicEngine, mut work: BoundaryWork) -> MagicOutcome {
    let Some(mut retained) = work.evaluation.take() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(available) = retained.credit.checked_add(u64::from(work.work_budget)) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let preparation = Preparation {
        baseline: retained.initial_remaining_work,
        state: work.working_state.clone(),
        cause: work
            .parent
            .map_or(CauseRef::Command(work.meta.command_id), CauseRef::Event),
        available,
        cursor: None,
    };
    let Prepared {
        initial,
        decision,
        yielded,
        remaining_credit,
        object,
        baseline,
        ..
    } = match prepare(
        engine,
        retained.object,
        &mut retained.evaluation,
        None,
        preparation,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    retained.object = object;
    retained.initial_remaining_work = baseline;
    // The mark of the resolving spell is all that such slices hold.
    let unchanged = work.events.iter().all(|event| {
        matches!(
            event.kind,
            crate::state::MagicEventKind::StackResolvingChanged { .. }
        )
    });
    if decision.is_none() && unchanged && retained.last_decision_revision.is_none() {
        match crate::game::commander_redirect::ask_in_work(engine, work.meta, object, &initial) {
            Ok(Some(outcome)) => return outcome,
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    if let Err(error) = append_slice(engine, &mut work, retained.object, initial) {
        return faulted(error);
    }
    retained.credit = remaining_credit;
    retained.resume_hash = retained.calculate_hash();
    let remaining = match super::modal::remaining_work(
        RulesQuery::new(
            &work.working_state,
            &engine.pack,
            &engine.characteristic_rules,
        ),
        retained.object,
        &retained.evaluation,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let Some(iterations) = super::clash_work::charged(
        retained.initial_remaining_work,
        retained.initial_clash_replenished_work,
        remaining,
        retained.evaluation.clash_replenished_work,
    )
    .and_then(|work| work.checked_add(object_coins::charged(&retained.evaluation)))
    .and_then(|work| work.checked_add(library_mill::charged(&retained.evaluation))) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(slices) = work.completed_slices.checked_add(1) else {
        return faulted(EngineFault::StateBasedIterationOverflow);
    };
    work.completed_iterations = iterations;
    work.completed_slices = slices;
    let decision = decision.map(|(player, stage)| ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(retained.object),
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: Some(retained.evaluation.clone()),
        answers: crate::game::command::ResolutionAnswers::default(),
    });
    work.evaluation = Some(retained);
    if yielded {
        return yield_work(engine, work);
    }
    if let Some(decision) = decision {
        let outcome = engine.commit_evaluation_work_choice(work, decision);
        return super::choice::committed_outcome(engine, outcome);
    }
    work.evaluation = None;
    work.stage = BoundaryStage::StateBasedActions;
    work.completed_iterations = 0;
    work.completed_slices = 0;
    work.frame.priority_holder = Some(engine.priority_starter());
    engine.resume_boundary_work(work)
}

fn yield_work(engine: &mut MagicEngine, work: BoundaryWork) -> MagicOutcome {
    let pending = PendingWork {
        stage: work.stage,
        completed_iterations: work.completed_iterations,
        completed_slices: work.completed_slices,
    };
    engine.boundary_work = Some(Box::new(work));
    MagicOutcome::WorkYield(pending)
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    work: &BoundaryWork,
) -> Result<(), EngineFault> {
    use EngineFault::InvalidInFlightCursor;
    if work.stage != BoundaryStage::Evaluation {
        return if work.evaluation.is_none() {
            Ok(())
        } else {
            Err(InvalidInFlightCursor)
        };
    }
    let retained = work.evaluation.as_ref().ok_or(InvalidInFlightCursor)?;
    let evaluation = &retained.evaluation;
    let object_coin_request = object_coins::pending(evaluation);
    let mill_request = library_mill::pending(evaluation);
    if retained.resume_hash != retained.calculate_hash()
        || evaluation.continuation.failed
        || evaluation.continuation.cursor.complete
        || !(evaluation.requests.is_empty()
            || evaluation.requests.len() == 1
                && (object_coin_request.is_some() || mill_request.is_some()))
        || work.frame.turn_start.is_some()
        || work.frame.priority_holder.is_some()
    {
        return Err(InvalidInFlightCursor);
    }
    let query = engine.query_environment().query(&work.working_state);
    let subject = super::context::Context::load(query, retained.object)?;
    let context = work
        .working_state
        .flow_context(work.frame.address)
        .map_err(|_| InvalidInFlightCursor)?;
    let stack = &context.flow().stack;
    if !super::modal::valid(query, &subject, evaluation)
        || !query.evaluation_references_are_valid(&evaluation.continuation)
        || !(query.is_resolving_object(retained.object)
            || (stack.resolving.is_none()
                && query.stack_objects().last().copied() == Some(retained.object)))
    {
        return Err(InvalidInFlightCursor);
    }
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(InvalidInFlightCursor)?;
    evaluation
        .continuation
        .validate_for_program(program, report)
        .map_err(|_| InvalidInFlightCursor)?;
    let required = if let Some(request) = object_coin_request {
        object_coins::validate_work(engine, work, retained.object, request)?;
        1
    } else if let Some(request) = mill_request {
        library_mill::validate_work(engine, work, retained.object, *request)?;
        library_mill::required(engine, evaluation)?
    } else {
        evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| InvalidInFlightCursor)?
    };
    if !super::clash_work::valid(evaluation, program, report.worst_case_work)
        || required <= retained.credit
        || retained.initial_remaining_work
            > frames_maximum_work(query, &subject, evaluation)?
                .checked_add(evaluation.clash_replenished_work)
                .ok_or(InvalidInFlightCursor)?
        || super::clash_work::charged(
            retained.initial_remaining_work,
            retained.initial_clash_replenished_work,
            super::modal::remaining_work(query, retained.object, evaluation)?,
            evaluation.clash_replenished_work,
        )
        .and_then(|work| work.checked_add(object_coins::charged(evaluation)))
        .and_then(|work| work.checked_add(library_mill::charged(evaluation)))
            != Some(work.completed_iterations)
        || retained.credit.checked_add(work.completed_iterations)
            != u64::from(work.work_budget).checked_mul(work.completed_slices)
    {
        return Err(InvalidInFlightCursor);
    }
    Ok(())
}

/// The work bound of an evaluation and of each resolution that waits for it.
fn frames_maximum_work(
    query: RulesQuery<'_>,
    subject: &super::context::Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let mut total = super::modal::maximum_work(query, subject, evaluation)?;
    let mut caller = evaluation.caller.as_deref();
    while let Some(frame) = caller {
        let waiting = super::context::Context::load(query, frame.object)?;
        total = total
            .checked_add(super::modal::maximum_work(
                query,
                &waiting,
                &frame.evaluation,
            )?)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        caller = frame.evaluation.caller.as_deref();
    }
    Ok(total)
}

/// Worst-case work for one pass over a verified block. Each operation's
/// own price excludes its nested instructions, which the cursor charges
/// as it enters each block and visits each item.
pub(super) fn block_work(ruleset: &vizier_rules::Ruleset, operations: &[Operation]) -> Option<u64> {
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
            Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => block_work(ruleset, operations)?,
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
