use std::borrow::Cow;

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::super::command::{faulted, rejected};
use super::super::evaluator::{DestroySelection, ProgramEffect};
use super::super::payment::ManaSourcePaymentPlan;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicEventKind, MagicOutcome,
    OptionalDestructionChoice, ResolutionContext, commit_stack_ability_effects,
    conditional_stack_effects, resolution_condition_holds,
};
use crate::state::{ManaRequirement, ObjectReference, StackChoices, TargetRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Payment {
    target: ObjectId,
    player: PlayerId,
    mana_amount: CheckedI64,
    life_amount: CheckedI64,
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    target: &ObjectReference,
    mana_amount: i64,
    life_amount: i64,
) -> MagicOutcome {
    let Some(payment) = current(engine, object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(target_object) = engine.rules_query().reference_object(target) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if payment.target != target_object.id
        || payment.mana_amount.get() != mana_amount
        || payment.life_amount.get() != life_amount
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    engine.suspend_resolution_for_payment(meta, object, payment.player)
}

pub(in crate::game) fn is_active(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return false;
    };
    matches!(
        in_flight.stage,
        super::super::in_flight::InFlightStage::Payment(_)
    ) && current(engine, object).is_some()
}

pub(in crate::game) fn payable_life(
    engine: &MagicEngine,
    subject: super::super::in_flight::InFlightSubject,
) -> Option<u64> {
    let super::super::in_flight::InFlightSubject::ResolutionAbility(object) = subject else {
        return None;
    };
    let payment = current(engine, object)?;
    let amount = u64::try_from(payment.life_amount.get()).ok()?;
    super::super::life_paid_mana::can_pay_life(engine.rules_query(), payment.player, amount)
        .then_some(amount)
}

pub(in crate::game) fn pay_life_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    choices: &StackChoices,
) -> MagicOutcome {
    let super::super::in_flight::InFlightSubject::ResolutionAbility(object) = subject else {
        return rejected(crate::game::CommandRejection::IllegalPaymentDecision);
    };
    if !is_active(engine, object) || payable_life(engine, subject).is_none() {
        return rejected(crate::game::CommandRejection::CannotPay);
    }
    if !engine.additional_costs_satisfied(decision_player, subject, choices) {
        return rejected(crate::game::CommandRejection::CannotPay);
    }
    finish_paid(engine, meta, decision_player, object, &[], true)
}

pub(super) fn finish_paid_if_active(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    object: ObjectId,
    sources: &[crate::game::ManaAbilityActivation],
) -> Option<MagicOutcome> {
    is_active(engine, object)
        .then(|| finish_paid(engine, meta, decision_player, object, sources, false))
}

pub(in crate::game) fn finish_paid_resolution_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    object: ObjectId,
    choices: &StackChoices,
    sources: &[crate::game::ManaAbilityActivation],
) -> MagicOutcome {
    finish_paid_if_active(engine, meta, decision_player, object, sources).unwrap_or_else(|| {
        engine.finish_paid_resolution_payment(meta, decision_player, object, choices, sources)
    })
}

pub(in crate::game) fn finish_declined_if_active(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> Option<MagicOutcome> {
    is_active(engine, object).then(|| finish_declined(engine, meta, object))
}

pub(in crate::game) fn requirements(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<ManaRequirement>> {
    current(engine, object).map(|payment| vec![ManaRequirement::Generic(payment.mana_amount)])
}

pub(in crate::game) fn current_payer(engine: &MagicEngine, object: ObjectId) -> Option<PlayerId> {
    current(engine, object).map(|payment| payment.player)
}

pub(in crate::game) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    object: ObjectId,
    sources: &[crate::game::ManaAbilityActivation],
    pay_life: bool,
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != super::super::in_flight::InFlightSubject::ResolutionAbility(object)
    }) {
        engine.in_flight = suspended;
        return rejected(crate::game::CommandRejection::IllegalPaymentDecision);
    }
    let subject = super::super::in_flight::InFlightSubject::ResolutionAbility(object);
    let Some(payment) = current(engine, object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    if payment.player != decision_player {
        engine.in_flight = suspended;
        return rejected(crate::game::CommandRejection::CannotPay);
    }
    if pay_life {
        if !sources.is_empty()
            || !super::super::life_paid_mana::can_pay_life(
                engine.rules_query(),
                decision_player,
                u64::try_from(payment.life_amount.get()).unwrap_or(u64::MAX),
            )
        {
            engine.in_flight = suspended;
            return rejected(crate::game::CommandRejection::CannotPay);
        }
        let player = engine
            .player(decision_player)
            .expect("life payer was checked");
        let before = player.life;
        let after = before
            .checked_sub(payment.life_amount)
            .expect("life payment was checked");
        let life_change = MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player: decision_player,
            before,
            after,
        };
        let outcome = finish(
            engine,
            meta,
            object,
            payment,
            true,
            ManaSourcePaymentPlan::default(),
            Some(life_change),
        );
        if !outcome.accepted_payment_boundary() {
            engine.in_flight = suspended;
        }
        return outcome;
    }

    let Some(player) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(crate::game::CommandRejection::UnknownPlayer);
    };
    let before_mana = player.mana.clone();
    // Only the floating mana the payer chose is spent, with what the
    // chosen sources make; the rest stays in the pool.
    let crate::game::mana_floating::Floating {
        chosen: floating_chosen,
        kept: floating_kept,
    } = engine.floating_for(suspended.as_ref(), decision_player);
    let mut payable_mana = floating_chosen;
    let special_sources = suspended
        .as_ref()
        .map_or(&[][..], |value| value.activated_special_mana.as_slice());
    let source_plan = match engine.source_activation_plan_for_subject(
        decision_player,
        subject,
        sources,
        special_sources,
        suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
        &mut payable_mana,
    ) {
        Ok(plan) => plan,
        Err(code) => {
            engine.in_flight = suspended;
            return rejected(code);
        }
    };
    let Some(spent) = super::super::mana::spend_mana(
        &payable_mana,
        &[ManaRequirement::Generic(payment.mana_amount)],
        &engine.mana_spend_kind_for_subject(subject),
        &engine.mana_spend_permissions_for_subject(decision_player, subject),
        engine.unlimited_mana_for(decision_player),
    ) else {
        engine.in_flight = suspended;
        return rejected(crate::game::CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    super::super::mana_damage::retain_cursor(
        engine,
        &source_plan.mana_activations,
        suspended.as_ref(),
    );
    let outcome = finish(
        engine,
        meta,
        object,
        payment,
        true,
        source_plan,
        Some(mana_change),
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(in crate::game) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != super::super::in_flight::InFlightSubject::ResolutionAbility(object)
    }) {
        engine.in_flight = suspended;
        return rejected(crate::game::CommandRejection::IllegalPaymentDecision);
    }
    let Some(payment) = current(engine, object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    let outcome = finish(
        engine,
        meta,
        object,
        payment,
        false,
        ManaSourcePaymentPlan::default(),
        None,
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

fn current(engine: &MagicEngine, object: ObjectId) -> Option<Payment> {
    let ability = engine
        .rules_query()
        .resolution_ability(object)
        .map(Cow::into_owned)?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects = conditional_stack_effects(
        engine.rules_query(),
        &ability,
        definition,
        true,
        None,
        &ability.choices,
    )
    .ok()?;
    let [
        ProgramEffect::AttachedObjectDestructionPayment {
            target,
            mana_amount,
            life_amount,
        },
    ] = effects.as_slice()
    else {
        return None;
    };
    let query = engine.rules_query();
    let target = query.reference_object(target)?.id;
    let player = if definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [vizier_content_magic::TriggerCapture::StepAttachedObject]
    }) {
        crate::game::trigger_reference::resolution_trigger_player(
            query,
            &ability,
            vizier_content_magic::TriggerPlayer::ActivePlayer,
        )?
    } else {
        engine.controller(target)?
    };
    Some(Payment {
        target,
        player,
        mana_amount: CheckedI64::new(*mana_amount),
        life_amount: CheckedI64::new(*life_amount),
    })
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    payment: Payment,
    paid: bool,
    source_plan: ManaSourcePaymentPlan,
    payment_change: Option<MagicEventKind>,
) -> MagicOutcome {
    let Some(ability) = engine
        .rules_query()
        .resolution_ability(object)
        .map(Cow::into_owned)
    else {
        return faulted(EngineFault::StackObject);
    };
    let Some(definition) = engine.pack.catalog().ability(ability.definition).cloned() else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let applies = match resolution_condition_holds(engine.rules_query(), &ability, &definition) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let context = ResolutionContext {
        applies,
        program: None,
        finalize: true,
        choices: ability.choices.clone(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan,
        payment_change: payment_change.into_iter().collect(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let evaluated = match engine.evaluate_ability_effects(&ability, &definition, &context) {
        Ok(mut evaluated) => {
            evaluated.effects = evaluated
                .effects
                .into_iter()
                .filter_map(|effect| match effect {
                    ProgramEffect::AttachedObjectDestructionPayment { target, .. }
                        if engine
                            .rules_query()
                            .reference_object(&target)
                            .is_some_and(|object| object.id == payment.target) =>
                    {
                        (!paid).then_some(ProgramEffect::Destroy {
                            selection: DestroySelection::Target(TargetRef::Object(payment.target)),
                            regeneration_allowed: true,
                        })
                    }
                    other => Some(other),
                })
                .collect();
            evaluated
        }
        Err(error) => return faulted(error),
    };
    let commit = match engine.plan_ability_effects(&reference, &ability, context, evaluated) {
        Ok(commit) => commit,
        Err(error) => return faulted(error),
    };
    commit_stack_ability_effects(engine, meta, object, commit)
}
