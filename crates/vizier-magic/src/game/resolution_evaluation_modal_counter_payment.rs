//! Stage one announced counter tax at its modal occurrence.
use super::{Prefix, Step, context::Context};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::mana_damage::{self, BoundaryDamageResume};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CounterPaymentInstruction, EvaluationRequest, ObjectReference, ProgramEvaluation,
    RulesSource, StackChoices, TargetRef,
};
use vizier_content_magic::CounterPaymentSpec;
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn current(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<CounterPaymentInstruction> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionAbility(object)
        || !matches!(cursor.stage, InFlightStage::Payment(_))
    {
        return None;
    }
    let EvaluationRequest::CounterPayment(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(*request)
}

pub(in crate::game) fn position(engine: &MagicEngine, cursor: &InFlightAction) -> Option<u32> {
    current(engine, cursor.subject.object_opt()?)?;
    cursor.evaluation.as_ref()?.mode_ordinal
}

pub(super) fn evaluated_request(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
    effects: &[ProgramEffect],
) -> Option<CounterPaymentInstruction> {
    let [
        ProgramEffect::CounterTargetUnlessControllerPays {
            target: TargetRef::Object(target),
            amount,
            tap_mana_lands_if_unpaid: false,
            empty_mana_pool_if_unpaid: false,
        },
    ] = effects
    else {
        return None;
    };
    let (program, _) = view.pack.verified_program(evaluation.program)?;
    if evaluation.mode_ordinal.is_none() || !CounterPaymentSpec::announced_mana_mode(program) {
        return None;
    }
    let spell = view.rules_query().stack_spell(*target)?;
    Some(CounterPaymentInstruction {
        target: *target,
        player: spell.controller,
        amount: (*amount).into(),
    })
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    request: CounterPaymentInstruction,
) -> Result<Step, EngineFault> {
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((
            request.player,
            InFlightStage::Payment(StackChoices::default()),
        )),
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    position: u32,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, Some(position))?;
    recover_request(engine, object, &context, &mut evaluation)?;
    if !matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::CounterPayment(request)) if request.player == player
    ) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(evaluation)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
    request: CounterPaymentInstruction,
) -> Result<(), EngineFault> {
    let payment = match (&cursor.stage, &cursor.boundary_damage) {
        (InFlightStage::Payment(choices), None) => Some((cursor.decision_player, choices)),
        (InFlightStage::DamageOrder { .. }, Some(progress)) => match &progress.resume {
            BoundaryDamageResume::Payment(choices) => Some((progress.player, choices.as_ref())),
            BoundaryDamageResume::Command | BoundaryDamageResume::ForcedMana(_) => None,
        },
        _ => None,
    };
    if payment != Some((request.player, &StackChoices::default())) || evaluation.requests.len() != 1
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let position = evaluation
        .mode_ordinal
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let query = engine.rules_query();
    let object = cursor.subject.object();
    let context = Context::load(query, object)?;
    let mut rebuilt = super::modal::new(query, &context, position)?;
    recover_request(engine, object, &context, &mut rebuilt)?;
    if evaluation.continuation != rebuilt.continuation || evaluation.requests != rebuilt.requests {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn recover_request(
    engine: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    // A mode of a modal ability can ask for the tax too (rule 700.2).
    match context {
        Context::Spell { .. } | Context::Ability(_) => {}
        Context::Inherent { .. } => {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !CounterPaymentSpec::announced_mana_mode(program) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let chunk = context.resume(
        engine.rules_query(),
        object,
        evaluation,
        report.worst_case_work,
    )?;
    let request = evaluated_request(engine, evaluation, &chunk.effects)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    evaluation
        .requests
        .push_back(EvaluationRequest::CounterPayment(request));
    Ok(())
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    plan: BoundaryPlan,
) -> MagicOutcome {
    let Some(mut evaluation) = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.clone())
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !matches!(
        evaluation.requests.pop_front(),
        Some(EvaluationRequest::CounterPayment(_))
    ) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let source = RulesSource::Object(ObjectReference::Live(object));
    let plan = match mana_damage::prepare(engine, meta, &source, plan) {
        Ok(mana_damage::Plan::Complete(plan)) => *plan,
        Ok(mana_damage::Plan::Choice(choice, progress)) => {
            return mana_damage::suspend(engine, meta, &choice, progress);
        }
        Err(error) => return faulted(error),
    };
    if let Some(cursor) = engine.in_flight.as_mut()
        && cursor.boundary_damage.take().is_some()
    {
        cursor.refresh_hash();
    }
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::FinishRequest(plan)),
    )
}
