//! A resolving instruction asks a player to pay one mana cost, through the
//! ordinary payment decision and reducer.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Prefix, Step, run, stage_prepared};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    CauseRef, DiscardInstruction, EvaluationRequest, EvaluationValue, MagicEventKind,
    ManaPaymentInstruction, ManaPaymentSettlement, ManaRequirement, ProgramEvaluation,
    StackChoices,
};
use vizier_core::ObjectId;
use vizier_rules::{ManaCostOperand, ManaCostSymbol, Operation, ScalarChoiceKind};

/// The payment that the resolution waits for.
pub(in crate::game) fn current(engine: &MagicEngine) -> Option<&ManaPaymentInstruction> {
    let cursor = engine.in_flight.as_ref()?;
    let EvaluationRequest::ManaPayment(request) = cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(request)
}

/// The most that permanents can help with the payment that waits (rule
/// 701.67).
pub(in crate::game) fn waterbend_maximum(engine: &MagicEngine) -> Option<u32> {
    current(engine)?.waterbend_maximum()
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &ManaPaymentInstruction,
) -> Result<(), EngineFault> {
    let answerable = match request.settlement {
        ManaPaymentSettlement::Answer(register) => {
            evaluation
                .continuation
                .registers
                .values
                .get(usize::from(register))
                == Some(&Some(EvaluationValue::PendingChoice(
                    ScalarChoiceKind::Boolean,
                )))
        }
        ManaPaymentSettlement::WaterbendOrDiscard(_) => true,
    };
    if !answerable
        || !engine.active_game().players.contains_key(&request.player)
        || request.cost.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
    request: &ManaPaymentInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, evaluation, request)?;
    if cursor.decision_player != request.player
        || !matches!(&cursor.stage, InFlightStage::Payment(choices) if *choices == StackChoices::default())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

/// Whether the availability search finds a way to pay. A player who left the
/// game pays nothing (rule 800.4f).
fn can_pay(view: &MagicEngine, object: ObjectId, request: &ManaPaymentInstruction) -> bool {
    let subject = InFlightSubject::ResolutionAbility(object);
    view.rules_query().player_is_playing(request.player)
        && (view.subject_has_plan(request.player, subject, &request.cost)
            || view.can_pay_with_special_sources(request.player, subject, &request.cost))
}

fn answer(
    evaluation: &mut ProgramEvaluation,
    register: u16,
    paid: bool,
) -> Result<(), EngineFault> {
    let slot = evaluation
        .continuation
        .registers
        .values
        .get_mut(usize::from(register))
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    *slot = Some(EvaluationValue::Bool(paid));
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &ManaPaymentInstruction,
) -> Result<Step, EngineFault> {
    // A player is not offered an impossible payment (rules 118.3 and 608.2d).
    let unpayable = match request.settlement {
        // A payment of any amount without printed mana can always be nothing.
        ManaPaymentSettlement::Answer(register)
            if any_amount(view, evaluation).is_none_or(|any| any.fixed > 0)
                && !can_pay(view, object, request) =>
        {
            Some(register)
        }
        ManaPaymentSettlement::Answer(_) | ManaPaymentSettlement::WaterbendOrDiscard(_) => None,
    };
    let decision = if let Some(register) = unpayable {
        evaluation.requests.pop_front();
        answer(evaluation, register, false)?;
        None
    } else {
        Some((
            request.player,
            InFlightStage::Payment(StackChoices::default()),
        ))
    };
    let (state, initial, events) =
        stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

/// Whether the instruction requires the payment and the payer's pool already
/// holds enough mana, so that the payer cannot decline (rule 118.3c). One
/// pass over the operations of the program and the pool.
fn required_and_covered(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
    request: &ManaPaymentInstruction,
) -> bool {
    let ManaPaymentSettlement::Answer(register) = request.settlement else {
        return false;
    };
    let required = engine
        .pack
        .verified_program(evaluation.program)
        .is_some_and(|(program, _)| requires(&program.operations, register));
    // The whole pool covers the cost, whatever part of it the payer has
    // chosen to spend.
    required
        && crate::game::mana::spend_mana(
            engine
                .player(request.player)
                .map_or(&[][..], |player| &player.mana),
            &request.cost,
            &engine.mana_spend_kind_for_subject(cursor.subject),
            &engine.mana_spend_permissions_for_subject(request.player, cursor.subject),
            engine.unlimited_mana_for(request.player),
        )
        .is_some()
}

/// Whether the payment that answers into `register` is a required one.
fn requires(operations: &[Operation], register: u16) -> bool {
    answers(operations, register, &|cost| cost.mandatory)
}

/// Whether a payment of this kind answers into `register`. One pass over the
/// operations of the program.
fn answers(
    operations: &[Operation],
    register: u16,
    kind: &impl Fn(&ManaCostOperand) -> bool,
) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::PayCost { out, cost, .. }
            if out.index == register && kind(cost))
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| answers(block, register, kind))
    })
}

/// A payment whose amount the payer gives it: any amount of mana, or one
/// cost any number of times. `fixed` is the mana that it has to pay first, or
/// the mana of one time.
#[derive(Clone, Copy)]
pub(in crate::game) struct AnyAmount {
    pub(in crate::game) fixed: i64,
    /// The request names a greatest amount.
    pub(in crate::game) bounded: bool,
    /// The requested cost is paid a whole number of times.
    pub(in crate::game) repeated: bool,
    /// The greatest number of units allowed by this request.
    pub(in crate::game) repetitions: Option<i64>,
}

/// The requirements of `unit` paid `times` times (rule 118.3).
pub(in crate::game) fn times(unit: &[ManaRequirement], times: i64) -> Vec<ManaRequirement> {
    (0..times).flat_map(|_| unit.iter().copied()).collect()
}

/// The payment that waits, when it is one of any amount of mana. One pass over
/// the operations of the program.
pub(in crate::game) fn any_amount(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Option<AnyAmount> {
    let Some(EvaluationRequest::ManaPayment(request)) = evaluation.requests.front() else {
        return None;
    };
    let ManaPaymentSettlement::Answer(register) = request.settlement else {
        return None;
    };
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let cost = operand(&program.operations, register)?;
    (cost.any || cost.repeated).then(|| AnyAmount {
        fixed: cost
            .symbols
            .iter()
            .map(|symbol| match *symbol {
                ManaCostSymbol::Generic(amount) => i64::from(amount),
                ManaCostSymbol::Colored(_)
                | ManaCostSymbol::Hybrid(..)
                | ManaCostSymbol::Colorless
                | ManaCostSymbol::Snow => 1,
            })
            .sum(),
        bounded: cost.generic.is_some(),
        repeated: cost.repeated,
        repetitions: cost.generic.filter(|_| cost.repeated).map(|bound| {
            let Some(Some(EvaluationValue::Int(count))) = evaluation
                .continuation
                .registers
                .values
                .get(usize::from(bound.index))
            else {
                return 0;
            };
            (*count).max(0)
        }),
    })
}

/// The cost of the payment that answers into `register`.
fn operand(operations: &[Operation], register: u16) -> Option<&ManaCostOperand> {
    operations.iter().find_map(|operation| {
        if let Operation::PayCost { out, cost, .. } = operation
            && out.index == register
        {
            return Some(cost);
        }
        vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .find_map(|block| operand(block, register))
    })
}

/// Add the spent mana to what the payments of any amount have gathered.
fn gather_amount(evaluation: &mut ProgramEvaluation, amount: i64) -> Result<(), EngineFault> {
    let gathered = evaluation
        .continuation
        .state
        .captures
        .entry(vizier_rules::GATHERED_AMOUNT_CAPTURE)
        .or_insert(EvaluationValue::Int(0));
    let EvaluationValue::Int(total) = gathered else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    *total = total.saturating_add(amount);
    Ok(())
}

/// Settle the payment that waits: `sources` pays it, and `None` declines it.
pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    sources: Option<&[ManaAbilityActivation]>,
) -> MagicOutcome {
    let Some(request) = current(engine).cloned() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(cursor) = engine.in_flight.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if sources.is_none() && required_and_covered(engine, &cursor, &evaluation, &request) {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let unbounded = any_amount(engine, &evaluation);
    evaluation.requests.pop_front();
    let mut plan = BoundaryPlan::default();
    if let Some(sources) = sources {
        let floating = engine.floating_for(Some(&cursor), request.player);
        let mut mana = floating.chosen;
        let sources = match engine.source_activation_plan_for_subject(
            request.player,
            cursor.subject,
            sources,
            &cursor.activated_special_mana,
            Some(&cursor.source_mana_rewards),
            &mut mana,
        ) {
            Ok(plan) => plan,
            Err(error) => return rejected(error),
        };
        let permissions = engine.mana_spend_permissions_for_subject(request.player, cursor.subject);
        // A payment of any amount spends each mana that the payer gave it.
        let cost = if let Some(any) = unbounded.filter(|any| any.repeated) {
            let total = mana
                .iter()
                .fold(0_i64, |total, unit| total.saturating_add(unit.amount.get()));
            // At least one whole time: a payer who pays nothing declines.
            if total == 0 || total.checked_rem(any.fixed) != Some(0) {
                return rejected(CommandRejection::CannotPay);
            }
            let number = total / any.fixed;
            if any.repetitions.is_some_and(|limit| number > limit) {
                return rejected(CommandRejection::CannotPay);
            }
            if let Err(error) = gather_amount(&mut evaluation, number) {
                return faulted(error);
            }
            times(&request.cost, number)
        } else if let Some(any) = unbounded {
            let total = mana
                .iter()
                .fold(0_i64, |total, unit| total.saturating_add(unit.amount.get()));
            let amount = total.saturating_sub(any.fixed);
            let mut cost = request.cost.clone();
            if any.bounded
                && let Some(ManaRequirement::Generic(maximum)) = cost.pop()
                && amount > maximum.get()
            {
                return rejected(CommandRejection::CannotPay);
            }
            if amount < 0 {
                return rejected(CommandRejection::CannotPay);
            }
            if let Err(error) = gather_amount(&mut evaluation, amount) {
                return faulted(error);
            }
            cost.push(ManaRequirement::Generic(amount.into()));
            cost
        } else {
            request.cost.clone()
        };
        let Some(mut payment) = crate::game::mana::spend_mana(
            &mana,
            &cost,
            &engine.mana_spend_kind_for_subject(cursor.subject),
            &permissions,
            engine.unlimited_mana_for(request.player),
        ) else {
            return rejected(CommandRejection::CannotPay);
        };
        crate::game::payment::waterbend::finalize(&mut payment);
        let Some(payer) = engine.player(request.player) else {
            return rejected(CommandRejection::UnknownPlayer);
        };
        plan.before = sources.mutations;
        plan.before_zone_change_batches = sources.zone_change_batches;
        plan.mana_activations = sources.mana_activations;
        plan.middle.push(MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: request.player,
            before: payer.mana.clone(),
            after: floating.kept.into_iter().chain(payment.remaining).collect(),
        });
    }
    let prefix = match request.settlement {
        ManaPaymentSettlement::Answer(register) => {
            if let Err(error) = answer(&mut evaluation, register, sources.is_some()) {
                return faulted(error);
            }
            Prefix::FinishRequest(plan)
        }
        ManaPaymentSettlement::WaterbendOrDiscard(discard_count)
            if sources.is_none() && discard_count > 0 =>
        {
            // The shared evaluator must see the discard only after the cost
            // decision.
            evaluation
                .requests
                .push_front(EvaluationRequest::Discard(DiscardInstruction {
                    player: request.player,
                    chooser: request.player,
                    count: i64::from(discard_count),
                    only_if_drawn: false,
                    revealed_spell_types: None,
                }));
            Prefix::RefreshRequest(plan)
        }
        ManaPaymentSettlement::WaterbendOrDiscard(_) => Prefix::FinishRequest(plan),
    };
    run(engine, meta, object, evaluation, Some(prefix))
}
