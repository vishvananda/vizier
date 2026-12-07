use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::evaluator::{DestroySelection, ProgramEffect, RuntimeQueries};
use super::payment::ManaSourcePaymentPlan;
use super::query::AbilityTargetQueries;
use super::resolve::stop_resolving;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    MagicEventKind, ManaRequirement, ObjectReference, ObjectRole, RulesSource, StackChoices,
    TargetRef,
};
use vizier_content_magic::CounterPaymentSpec;

use super::amass::{finish_prefix as finish_payment_prefix, has_amass_tail};

/// What an unpaid optional resolution cost does, and which resource pays it.
///
/// The program declares this through its amount operand: the reserved
/// toughness encoding names a life cost that destroys the target permanent,
/// and every other amount is a mana cost that counters the target stack
/// object. Both share this module's suspended-payment machinery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnpaidOutcome {
    /// Counter the target stack object, as Force Spike does, for mana.
    CounterTarget,
    /// Destroy the target permanent, as Essence Vortex does, for life.
    ///
    /// The only wording that prices a target's toughness in life also forbids
    /// regenerating what it destroys, so the destruction is never replaceable.
    DestroyTarget,
}

impl UnpaidOutcome {
    const fn of(amount: i64) -> Self {
        if amount == CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL {
            Self::DestroyTarget
        } else {
            Self::CounterTarget
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Payment {
    pub target: ObjectId,
    pub player: PlayerId,
    pub amount: CheckedI64,
    pub alternatives: Option<(crate::state::Color, CheckedI64)>,
    pub unpaid: UnpaidOutcome,
    pub tap_mana_lands_if_unpaid: bool,
    pub empty_mana_pool_if_unpaid: bool,
}

impl Payment {
    pub(super) const fn pays_life(&self) -> bool {
        matches!(self.unpaid, UnpaidOutcome::DestroyTarget)
    }
}

pub(super) fn begin_for_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [effect, tail @ ..] = effects else {
        return None;
    };
    if !has_supported_tail(tail)
        && !engine
            .rules_query()
            .stack_spell(spell_object)
            .and_then(|spell| engine.pack.catalog().program(spell.program))
            .is_some_and(super::counter_unless_paid_sequence::has_tail)
    {
        return None;
    }
    match effect {
        ProgramEffect::CounterTargetUnlessControllerPays {
            target,
            amount,
            tap_mana_lands_if_unpaid,
            empty_mana_pool_if_unpaid,
        } => Some(begin(
            engine,
            meta,
            spell_object,
            target,
            *amount,
            *tap_mana_lands_if_unpaid,
            *empty_mana_pool_if_unpaid,
        )),
        ProgramEffect::CounterTargetUnlessControllerPaysAlternatives {
            target,
            tap_mana_lands_if_unpaid,
            empty_mana_pool_if_unpaid,
            ..
        } => Some(begin_alternatives(
            engine,
            meta,
            spell_object,
            target,
            *tap_mana_lands_if_unpaid,
            *empty_mana_pool_if_unpaid,
        )),
        _ => None,
    }
}

pub(super) fn begin_for_resolution_ability_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [effect] = effects else {
        return None;
    };
    let payment = counter_payment_from_effect(engine, effect)?;
    Some(begin_resolution_ability(engine, meta, object, payment))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    target: &TargetRef,
    amount: i64,
    tap_mana_lands_if_unpaid: bool,
    empty_mana_pool_if_unpaid: bool,
) -> MagicOutcome {
    let Some(payment) = current(engine, spell_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let TargetRef::Object(target) = *target else {
        return faulted(EngineFault::UnsupportedTeamTarget);
    };
    if payment.target != target
        || payment.unpaid != UnpaidOutcome::of(amount)
        || payment.tap_mana_lands_if_unpaid != tap_mana_lands_if_unpaid
        || payment.empty_mana_pool_if_unpaid != empty_mana_pool_if_unpaid
        || (payment.unpaid == UnpaidOutcome::CounterTarget && payment.amount.get() != amount)
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    begin_current_payment(engine, meta, spell_object, payment)
}

fn begin_alternatives(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    target: &TargetRef,
    tap_mana_lands_if_unpaid: bool,
    empty_mana_pool_if_unpaid: bool,
) -> MagicOutcome {
    let Some(payment) = current(engine, spell_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let TargetRef::Object(target) = *target else {
        return faulted(EngineFault::UnsupportedTeamTarget);
    };
    if payment.target != target
        || payment.alternatives.is_none()
        || payment.tap_mana_lands_if_unpaid != tap_mana_lands_if_unpaid
        || payment.empty_mana_pool_if_unpaid != empty_mana_pool_if_unpaid
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    begin_current_payment(engine, meta, spell_object, payment)
}

fn begin_current_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    payment: Payment,
) -> MagicOutcome {
    // A zero cost still needs the payer's acknowledgment (CR 118.5).
    let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_payment(
        &engine.state,
        meta,
        spell_object,
        payment.player,
        StackChoices::default(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(in_flight);
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

fn begin_resolution_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    payment: Payment,
) -> MagicOutcome {
    if current_resolution_ability(engine, object) != Some(payment) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let in_flight = match super::in_flight::InFlightAction::for_resolution_payment(
        &engine.state,
        meta,
        object,
        payment.player,
        StackChoices::default(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(in_flight);
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

pub(super) fn current(engine: &MagicEngine, spell_object: ObjectId) -> Option<Payment> {
    let state = engine.state.objects().get(spell_object)?;
    let ObjectRole::Spell(spell) = &state.role else {
        return None;
    };
    let effect = counter_action_effect(engine, spell_object, spell)?;
    counter_payment_from_effect(engine, &effect)
}

pub(super) fn current_resolution_ability(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Payment> {
    if let Some(request) =
        super::resolution_evaluation::modal_counter_payment::current(engine, object)
    {
        return Some(Payment {
            target: request.target,
            player: request.player,
            amount: request.amount,
            alternatives: None,
            unpaid: UnpaidOutcome::CounterTarget,
            tap_mana_lands_if_unpaid: false,
            empty_mana_pool_if_unpaid: false,
        });
    }
    let ability = engine.rules_query().resolution_ability(object)?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine.rules_query(),
        &ability,
        definition,
        true,
        None,
        &ability.choices,
    )
    .ok()?;
    let [effect] = effects.as_slice() else {
        return None;
    };
    counter_payment_from_effect(engine, effect)
}

fn counter_payment_from_effect(engine: &MagicEngine, effect: &ProgramEffect) -> Option<Payment> {
    let (target, amount, alternatives, tap_mana_lands_if_unpaid, empty_mana_pool_if_unpaid) =
        match effect {
            ProgramEffect::CounterTargetUnlessControllerPays {
                target,
                amount,
                tap_mana_lands_if_unpaid,
                empty_mana_pool_if_unpaid,
            } => (
                target.clone(),
                *amount,
                None,
                *tap_mana_lands_if_unpaid,
                *empty_mana_pool_if_unpaid,
            ),
            ProgramEffect::CounterTargetUnlessControllerPaysAlternatives {
                target,
                colored,
                generic_amount,
                tap_mana_lands_if_unpaid,
                empty_mana_pool_if_unpaid,
            } => (
                target.clone(),
                1,
                Some((*colored, CheckedI64::new(*generic_amount))),
                *tap_mana_lands_if_unpaid,
                *empty_mana_pool_if_unpaid,
            ),
            _ => return None,
        };
    let TargetRef::Object(target) = target else {
        return None;
    };
    let unpaid = UnpaidOutcome::of(amount);
    // Destroying a permanent has nothing to do with its controller's lands or
    // pool, so a program that asked for both policies is not this effect.
    if unpaid == UnpaidOutcome::DestroyTarget
        && (tap_mana_lands_if_unpaid || empty_mana_pool_if_unpaid)
    {
        return None;
    }
    // Only the life cost is unknown until resolution, and a creature whose
    // toughness is negative costs nothing rather than repaying its controller.
    let amount = match unpaid {
        UnpaidOutcome::CounterTarget => amount,
        UnpaidOutcome::DestroyTarget => {
            RuntimeQueries::target_toughness(&engine.rules_query(), &TargetRef::Object(target))?
                .max(0)
        }
    };
    Some(Payment {
        target,
        player: engine.controller(target)?,
        amount: CheckedI64::new(amount),
        alternatives,
        unpaid,
        tap_mana_lands_if_unpaid,
        empty_mana_pool_if_unpaid,
    })
}

/// The fixed mana choices exposed while a counter-payment resolution is suspended.
pub(super) fn alternatives(
    engine: &MagicEngine,
    spell_object: ObjectId,
) -> Option<Vec<Vec<ManaRequirement>>> {
    let payment = current(engine, spell_object)?;
    if payment.pays_life() {
        return None;
    }
    Some(payment_requirements(payment))
}

pub(super) fn resolution_ability_alternatives(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<Vec<ManaRequirement>>> {
    let payment = current_resolution_ability(engine, object)?;
    if payment.pays_life() {
        return None;
    }
    Some(payment_requirements(payment))
}

pub(super) fn resolution_ability_requirements(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Vec<ManaRequirement>> {
    resolution_ability_alternatives(engine, object)?
        .into_iter()
        .next()
}

pub(super) fn is_active_resolution_ability(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        engine.in_flight.as_ref(),
        Some(in_flight)
            if in_flight.subject == super::in_flight::InFlightSubject::ResolutionAbility(object)
                && matches!(in_flight.stage, super::in_flight::InFlightStage::Payment(_))
    ) && current_resolution_ability(engine, object).is_some()
}

fn payment_requirements(payment: Payment) -> Vec<Vec<ManaRequirement>> {
    match payment.alternatives {
        Some((color, generic)) => vec![
            vec![ManaRequirement::Colored(color, CheckedI64::new(1))],
            vec![ManaRequirement::Generic(generic)],
        ],
        None => vec![vec![ManaRequirement::Generic(payment.amount)]],
    }
}

/// A resolution payment the target's controller makes in life rather than
/// mana, which offers no mana sources and needs no mana requirements.
pub(super) fn pays_life_on_resolution(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> bool {
    life_payment_amount(engine, subject).is_some()
}

pub(super) fn life_payment_amount(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<u64> {
    let super::in_flight::InFlightSubject::ResolutionSpell(object) = subject else {
        return None;
    };
    let payment = current(engine, object).filter(Payment::pays_life)?;
    u64::try_from(payment.amount.get()).ok()
}

fn counter_action_effect(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
) -> Option<ProgramEffect> {
    action_effects(engine, spell_object, spell).map(|(counter, _)| counter)
}

fn trailing_action_effect(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
) -> Option<ProgramEffect> {
    action_effects(engine, spell_object, spell).and_then(|(_, schedule)| schedule)
}

fn action_effects(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
) -> Option<(ProgramEffect, Option<ProgramEffect>)> {
    let ability = engine.spell_ability(spell_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    // A mode's first selected program also sits on the spell row. Its tax
    // belongs to the retained occurrence, never the standalone spell owner.
    if ability.mode_choice.is_some() && CounterPaymentSpec::fixed_mana_mode(program).is_some() {
        return None;
    }
    let parameters = super::resolve::spell_program_inputs_for_source(
        program,
        ability,
        &spell.choices,
        spell.controller,
        &ObjectReference::Live(spell_object),
    )?;
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        groups: &ability.targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(spell_object),
        variables: Some(&spell.choices.variables),
    };
    if super::counter_unless_paid_sequence::has_tail(program) {
        let effects = super::counter_unless_paid_sequence::prefix_effects(
            &queries,
            engine.pack.ruleset(),
            program,
            verification,
            parameters,
        )
        .ok()?;
        let [counter] = effects.as_slice() else {
            return None;
        };
        return Some((counter.clone(), None));
    }
    let effects = super::evaluator::evaluate_verified(
        &queries,
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    let [counter, tail @ ..] = effects.as_slice() else {
        return None;
    };
    if !has_supported_tail(tail) {
        return None;
    }
    Some((counter.clone(), tail.first().cloned()))
}

fn has_supported_tail(effects: &[ProgramEffect]) -> bool {
    effects.len() <= 1
        && effects.iter().all(|effect| {
            matches!(
                effect,
                ProgramEffect::ScheduleProgram { .. }
                    | ProgramEffect::CoreAction(
                        super::evaluator::CoreActionEffect::Amass { .. }
                            | super::evaluator::CoreActionEffect::SuspectObject { .. }
                    )
                    | ProgramEffect::Proposal(crate::state::EvaluatedProposal::Draw { .. })
            )
        })
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    spell_object: ObjectId,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != super::in_flight::InFlightSubject::ResolutionSpell(spell_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let subject = super::in_flight::InFlightSubject::ResolutionSpell(spell_object);
    let Some(payment) = current(engine, spell_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    if payment.pays_life() {
        let Some(cost) = u64::try_from(payment.amount.get()).ok() else {
            engine.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        };
        if payment.player != decision_player
            || !sources.is_empty()
            || !super::life_paid_mana::can_pay_life(engine.rules_query(), decision_player, cost)
        {
            engine.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        }
        let player = engine
            .player(decision_player)
            .expect("life payer was checked");
        let before_life = player.life;
        let after_life = before_life
            .checked_sub(payment.amount)
            .expect("life payment was checked");
        let life_change = MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player: decision_player,
            before: before_life,
            after: after_life,
        };
        let outcome = finish(
            engine,
            meta,
            spell_object,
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
        return rejected(CommandRejection::UnknownPlayer);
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
    let Some(spent) = engine.spend_payment_alternatives(
        suspended.as_ref().expect("checked payment cursor"),
        sources,
        &payable_mana,
        &payment_requirements(payment),
    ) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let outcome = finish(
        engine,
        meta,
        spell_object,
        true,
        source_plan,
        Some(mana_change),
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != super::in_flight::InFlightSubject::ResolutionSpell(spell_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let outcome = finish(
        engine,
        meta,
        spell_object,
        false,
        ManaSourcePaymentPlan::default(),
        None,
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn finish_paid_resolution_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    object: ObjectId,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let payment = current_resolution_ability(engine, object);
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
    let Some(payment) = payment else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    if payment.pays_life() || payment.player != decision_player {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    }
    let Some(player) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::UnknownPlayer);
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
    let Some(spent) = engine.spend_payment_alternatives(
        suspended.as_ref().expect("checked payment cursor"),
        sources,
        &payable_mana,
        &payment_requirements(payment),
    ) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    if suspended
        .as_ref()
        .is_some_and(|cursor| cursor.evaluation.is_some())
    {
        engine.in_flight.clone_from(&suspended);
    }
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let outcome = finish_resolution_ability(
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

pub(super) fn finish_declined_resolution_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let payment = current_resolution_ability(engine, object);
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(payment) = payment else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    if suspended
        .as_ref()
        .is_some_and(|cursor| cursor.evaluation.is_some())
    {
        engine.in_flight.clone_from(&suspended);
    }
    let outcome = finish_resolution_ability(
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

fn finish_resolution_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    payment: Payment,
    paid: bool,
    source_plan: ManaSourcePaymentPlan,
    payment_change: Option<MagicEventKind>,
) -> MagicOutcome {
    let mut requests = Vec::new();
    if !paid {
        match engine.counter_request(&TargetRef::Object(payment.target)) {
            Ok(Some(request)) => requests.push(request),
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    if super::resolution_evaluation::modal_counter_payment::current(engine, object).is_some() {
        return super::resolution_evaluation::modal_counter_payment::finish(
            engine,
            meta,
            object,
            BoundaryPlan {
                before: source_plan.mutations,
                before_zone_change_batches: source_plan.zone_change_batches,
                middle: payment_change.into_iter().collect(),
                zone_change_batches: (!requests.is_empty())
                    .then_some(requests)
                    .into_iter()
                    .collect(),
                mana_activations: source_plan.mana_activations,
                ..BoundaryPlan::default()
            },
        );
    }
    super::triggers::commit_stack_ability_effects(
        engine,
        meta,
        object,
        super::triggers::StackEffectCommit {
            finalize: true,
            source_plan,
            payment_change: payment_change.into_iter().collect(),
            mutations: Vec::new(),
            after: Vec::new(),
            damage: super::prevention::DamageResolution::Complete {
                damage: None,
                mutations: Vec::new(),
            },
            draws: Vec::new(),
            random_discards: Vec::new(),
            requests,
            payment_zone_changes: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
        },
    )
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    paid: bool,
    mut source_plan: ManaSourcePaymentPlan,
    mana_change: Option<MagicEventKind>,
) -> MagicOutcome {
    let Some(payment) = current(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let Some(owner) = engine.owner(spell_object) else {
        return faulted(EngineFault::SpellOwner);
    };
    let mut before = super::resolve::resolving_mutations(engine, spell_object);
    let Some(spell) = engine.rules_query().stack_spell(spell_object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    let tail = trailing_action_effect(engine, spell_object, &spell);
    let instruction_pending = matches!(
        tail,
        Some(ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::SuspectObject { .. }
        ))
    ) || engine
        .pack
        .catalog()
        .program(spell.program)
        .is_some_and(super::counter_unless_paid_sequence::has_tail)
        || matches!(tail, Some(ProgramEffect::Proposal(crate::state::EvaluatedProposal::Draw { count, .. })) if count > 0);
    if let Some(ProgramEffect::ScheduleProgram {
        ability,
        boundary,
        captures,
    }) = tail
    {
        let Some(effect_id) = engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .ok()
            .and_then(|mut ids| ids.pop())
        else {
            return faulted(EngineFault::EffectIdentity);
        };
        let event = match super::schedule::program_event(
            engine.rules_query(),
            effect_id,
            super::schedule::ScheduledProgramContext {
                source: ObjectReference::Live(spell_object),
                controller: spell.controller,
                provenance_program: spell.program,
            },
            ability,
            boundary,
            captures.as_slice(),
        ) {
            Ok(event) => event,
            Err(error) => return faulted(error),
        };
        before.push(event);
    }
    let mut middle = Vec::new();
    if paid {
        before.append(&mut source_plan.mutations);
        if let Some(mana_change) = mana_change {
            middle.push(mana_change);
        }
    } else {
        if payment.tap_mana_lands_if_unpaid {
            match super::target_player_mana::tap_land_mutations(
                engine.rules_query(),
                payment.player,
                true,
            ) {
                Ok(mut mutations) => before.append(&mut mutations),
                Err(error) => return faulted(error),
            }
        }
        if payment.empty_mana_pool_if_unpaid {
            match super::target_player_mana::empty_mana_pool_mutation(
                engine.rules_query(),
                payment.player,
            ) {
                Ok(Some(mutation)) => before.push(mutation),
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
        }
    }
    let mut zone_change_batches = Vec::new();
    if !paid {
        match payment.unpaid {
            UnpaidOutcome::DestroyTarget => match engine.destruction_plan(
                DestroySelection::Target(TargetRef::Object(payment.target)),
                false,
            ) {
                Ok(plan) => {
                    if !plan.requests.is_empty() {
                        zone_change_batches.push(plan.requests);
                    }
                    before.extend(plan.mutations);
                }
                Err(error) => return faulted(error),
            },
            UnpaidOutcome::CounterTarget => {
                match engine.counter_request(&TargetRef::Object(payment.target)) {
                    Ok(Some(request)) => zone_change_batches.push(vec![request]),
                    Ok(None) => {}
                    Err(error) => return faulted(error),
                }
            }
        }
    }
    let stack_exit = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => return faulted(error),
    };
    let amass_pending = has_amass_tail(engine, spell_object);
    // The instruction cursor stages the payment and unpaid outcome before
    // evaluating the remaining instructions and their replacements, then exits the spell last.
    if !amass_pending && !instruction_pending {
        zone_change_batches.push(vec![stack_exit]);
    }
    let plan = BoundaryPlan {
        before,
        before_zone_change_batches: source_plan.zone_change_batches,
        middle,
        zone_change_batches,
        after: if amass_pending || instruction_pending {
            Vec::new()
        } else {
            vec![stop_resolving(engine, spell_object)]
        },
        mana_activations: source_plan.mana_activations,
        ..BoundaryPlan::default()
    };
    if instruction_pending {
        return super::resolution_evaluation::begin_after_counter_payment(
            engine,
            meta,
            spell_object,
            plan,
        );
    }
    if amass_pending {
        return finish_payment_prefix(engine, meta, spell_object, &spell, plan);
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        plan,
        engine.priority_starter(),
    )
}
