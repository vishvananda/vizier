//! Resumable per-target payments for combat spells.

use vizier_content_magic::AbilityDefId;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::evaluator::{
    ProgramCapture, ProgramCaptureValue, ProgramEffect, RuntimeQueries, evaluate_verified,
};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::payment::ManaSourcePaymentPlan;
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{StagedSpellPrelude, start_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    Color, MagicEventKind, ManaRequirement, ObjectReference, ObjectRole, RulesSource, SpellState,
    StackChoices, TargetRef, VariableId,
};
use vizier_rules::ObjectRelationKind;

#[path = "combat_target_payment_order.rs"]
pub(in crate::game) mod order;
#[cfg(test)]
#[path = "combat_target_payment_order_tests.rs"]
mod order_tests;

const TARGET_INDEX: VariableId = VariableId(u32::MAX);
const PAYMENT_LEVEL: VariableId = VariableId(u32::MAX - 1);
// The payment cursor already carries the ordered attacker incarnations and
// index. Reserved variable keys record which earlier offers were declined.
const DECLINED_INDEX_BASE: u32 = u32::MAX - 1 - vizier_rules::MAXIMUM_BOUNDED_ITEMS as u32;
const DELAYED_TARGET_CAPTURE: u16 = 1;

#[derive(Clone)]
pub(super) struct PaymentContext {
    pub targets: Vec<TargetRef>,
    pub ability: AbilityDefId,
    pub index: usize,
    /// The amount this offer asks for. A spell offers its partial payment
    /// before its full payment.
    pub level: i64,
    pub full_payment: i64,
    pub partial_payment: i64,
    pub target: TargetRef,
    pub player: PlayerId,
    pub first_strike: bool,
    color: Option<Color>,
    declined: Vec<usize>,
}

impl PaymentContext {
    pub(super) fn requirements(&self) -> Vec<ManaRequirement> {
        let mut requirements = Vec::with_capacity(2);
        if self.level > 0 {
            requirements.push(ManaRequirement::Generic(CheckedI64::new(self.level)));
        }
        if let Some(color) = self.color {
            requirements.push(ManaRequirement::Colored(color, CheckedI64::new(1)));
        }
        requirements
    }

    pub(super) fn record_decline(&mut self) {
        self.declined.push(self.index);
    }

    pub(super) fn has_declines(&self) -> bool {
        !self.declined.is_empty()
    }

    pub(super) fn declined_effects(
        &self,
        query: RulesQuery<'_>,
        controller: PlayerId,
    ) -> Vec<ProgramEffect> {
        self.declined
            .iter()
            .flat_map(|&index| self.decline_effects(query, controller, &self.targets[index]))
            .collect()
    }

    fn decline_effects(
        &self,
        query: RulesQuery<'_>,
        controller: PlayerId,
        target: &TargetRef,
    ) -> Vec<ProgramEffect> {
        if self.first_strike {
            return first_strike_effects(query, self.ability, target, controller);
        }
        if matches!(target, TargetRef::Object(object) if query.object(*object).is_some()) {
            return vec![ProgramEffect::CreateSourceCombatDamagePrevention {
                target: target.clone(),
            }];
        }
        Vec::new()
    }

    pub(super) fn next_ability_choices(&self, cursor: &InFlightAction) -> Option<StackChoices> {
        let InFlightStage::Payment(mut choices) = cursor.stage.clone() else {
            return None;
        };
        let index = u32::try_from(self.index).ok()?;
        choices
            .variables
            .insert(TARGET_INDEX, CheckedI64::new(i64::from(index) + 1));
        if self.declined.last().copied() == Some(self.index) {
            choices
                .variables
                .insert(VariableId(DECLINED_INDEX_BASE + index), CheckedI64::new(1));
        }
        Some(choices)
    }
}

struct AdvanceInput {
    context: PaymentContext,
    effects: Vec<ProgramEffect>,
    source_plan: ManaSourcePaymentPlan,
    mana_change: Option<MagicEventKind>,
    suspended: Option<InFlightAction>,
}

pub(super) struct AbilityAttackerPayment {
    pub(super) object: ObjectId,
    pub(super) context: PaymentContext,
    pub(super) declined: bool,
    pub(super) source_plan: ManaSourcePaymentPlan,
    pub(super) payment_change: Option<MagicEventKind>,
    pub(super) suspended: InFlightAction,
}

pub(super) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    match effects {
        [
            ProgramEffect::CombatTargetPayment {
                targets,
                color: None,
                ..
            },
        ] => Some(begin(engine, meta, spell_object, spell, targets)),
        _ => None,
    }
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    targets: &[TargetRef],
) -> MagicOutcome {
    let Some(ProgramEffect::CombatTargetPayment {
        targets: expected_targets,
        full_payment,
        partial_payment,
        color: None,
        ..
    }) = combat_action_effect(engine, spell_object)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if expected_targets != targets {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if targets.is_empty() {
        return engine.resolve_staged_program_spell(
            meta,
            spell_object,
            spell,
            Vec::new(),
            StagedSpellPrelude::default(),
        );
    }
    begin_target_payments(
        engine,
        meta,
        InFlightSubject::ResolutionSpell(spell_object),
        targets,
        first_spell_payment(full_payment, partial_payment),
    )
}

fn first_spell_payment(full: i64, partial: i64) -> i64 {
    if partial > 0 && partial < full {
        partial
    } else {
        full
    }
}

pub(super) fn begin_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    targets: &[TargetRef],
    payment: i64,
) -> MagicOutcome {
    if targets.is_empty() {
        return super::triggers::finish_resolution_ability_effects(
            engine,
            meta,
            object,
            Vec::new(),
        );
    }
    begin_target_payments(
        engine,
        meta,
        InFlightSubject::ResolutionAbility(object),
        targets,
        payment,
    )
}

fn begin_target_payments(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    targets: &[TargetRef],
    payment: i64,
) -> MagicOutcome {
    let object = subject.object();
    let decision = match order::begin(engine, targets) {
        Ok(order::Progress::Order { player, candidates }) => (
            player,
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        ),
        Ok(order::Progress::Payment(ordered)) => {
            let Some(player) = order::controller(engine, &ordered[0]) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            (
                player,
                InFlightStage::Payment(ordered_payment_choices(0, payment, &ordered)),
            )
        }
        Err(error) => return faulted(error),
    };
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        BoundaryPlan {
            before: vec![start_resolving(engine, object)],
            ..BoundaryPlan::default()
        },
        ResolutionDecision {
            subject,
            player: decision.0,
            stage: decision.1,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    );
    if !matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_)
    ) {
        return outcome;
    }
    if let Some(choice) = engine.pending_object_choice_decision() {
        MagicOutcome::SuspendedObjectChoice(choice)
    } else {
        engine.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }
}

pub(super) fn is_active(engine: &MagicEngine, spell_object: ObjectId) -> bool {
    current_payment(engine, spell_object).is_some()
}

pub(super) fn valid_payment_choices(
    engine: &MagicEngine,
    spell_object: ObjectId,
    choices: &StackChoices,
) -> bool {
    payment_context(engine, spell_object, choices).is_some_and(|context| {
        engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| context.player == cursor.decision_player)
    })
}

pub(super) fn current_ability_payer(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PlayerId> {
    let context = payment_context(engine, object, choices)?;
    supports_ability_payment(
        context.full_payment,
        context.partial_payment,
        context.first_strike,
        context.color,
    )
    .then_some(context.player)
}

pub(super) fn supports_ability_payment(
    full: i64,
    partial: i64,
    first_strike: bool,
    color: Option<Color>,
) -> bool {
    full == partial && (first_strike || color.is_some())
}

pub(super) fn current_payment(
    engine: &MagicEngine,
    spell_object: ObjectId,
) -> Option<PaymentContext> {
    let cursor = engine.in_flight.as_ref()?;
    if !matches!(
        cursor.subject,
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)
            if object == spell_object
    ) {
        return None;
    }
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    payment_context(engine, spell_object, choices)
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    spell_object: ObjectId,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let Some(context) = current_payment(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if context.player != decision_player {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let suspended = engine.in_flight.take();
    let subject = suspended.as_ref().map(|value| value.subject);
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || !matches!(
                value.subject,
                InFlightSubject::ResolutionSpell(object)
                    | InFlightSubject::ResolutionAbility(object)
                    if object == spell_object
            )
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(player) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::UnknownPlayer);
    };
    let before_mana = player.mana.clone();
    let unlimited = engine.unlimited_mana_for(decision_player);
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
    let Some(subject) = subject else {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    };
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
    let permissions = engine.mana_spend_permissions_for_subject(decision_player, subject);
    let Some(spent) = super::mana::spend_mana(
        &payable_mana,
        &context.requirements(),
        &super::mana::ManaSpendKind::Other,
        &permissions,
        unlimited,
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
    let effects = (!context.first_strike
        && context.color.is_none()
        && context.level == context.partial_payment)
        .then(|| ProgramEffect::CreateObjectCombatDamagePrevention {
            target: context.target.clone(),
        })
        .into_iter()
        .collect();
    if matches!(subject, InFlightSubject::ResolutionAbility(_)) {
        return super::triggers::continue_attacker_ability_payment(
            engine,
            meta,
            AbilityAttackerPayment {
                object: spell_object,
                context,
                declined: false,
                source_plan,
                payment_change: Some(mana_change),
                suspended: suspended.expect("validated ability payment"),
            },
        );
    }
    let Some(spell) = spell_state(engine, spell_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    };
    advance(
        engine,
        meta,
        spell_object,
        &spell,
        AdvanceInput {
            context,
            effects,
            source_plan,
            mana_change: Some(mana_change),
            suspended,
        },
    )
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
) -> MagicOutcome {
    let Some(context) = current_payment(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if context.first_strike || context.color.is_some() {
        let Some(suspended) = engine.in_flight.take() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if !suspended.matches_resume_meta(meta) {
            engine.in_flight = Some(suspended);
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        if matches!(suspended.subject, InFlightSubject::ResolutionAbility(_)) {
            return super::triggers::continue_attacker_ability_payment(
                engine,
                meta,
                AbilityAttackerPayment {
                    object: spell_object,
                    context,
                    declined: true,
                    source_plan: ManaSourcePaymentPlan::default(),
                    payment_change: None,
                    suspended,
                },
            );
        }
        let Some(spell) = spell_state(engine, spell_object) else {
            engine.in_flight = Some(suspended);
            return faulted(EngineFault::StackObject);
        };
        let effects =
            context.decline_effects(engine.rules_query(), spell.controller, &context.target);
        return advance(
            engine,
            meta,
            spell_object,
            &spell,
            AdvanceInput {
                context,
                effects,
                source_plan: ManaSourcePaymentPlan::default(),
                mana_change: None,
                suspended: Some(suspended),
            },
        );
    }
    if context.level != context.full_payment {
        let Some(cursor) = engine.in_flight.as_mut() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if !cursor.matches_resume_meta(meta)
            || cursor.subject != InFlightSubject::ResolutionSpell(spell_object)
        {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let InFlightStage::Payment(mut choices) = cursor.stage.clone() else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        choices
            .variables
            .insert(PAYMENT_LEVEL, CheckedI64::new(context.full_payment));
        if let Err(error) = cursor.begin_payment(choices) {
            return faulted(error);
        }
        return engine.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        );
    }
    let Some(spell) = spell_state(engine, spell_object) else {
        return faulted(EngineFault::StackObject);
    };
    let delayed = ProgramEffect::ScheduleProgram {
        second: false,
        ability: context.ability,
        boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
        captures: vec![ProgramCapture {
            tag: DELAYED_TARGET_CAPTURE,
            value: ProgramCaptureValue::Target(context.target.clone()),
        }],
    };
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != InFlightSubject::ResolutionSpell(spell_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    advance(
        engine,
        meta,
        spell_object,
        &spell,
        AdvanceInput {
            context,
            effects: vec![delayed],
            source_plan: ManaSourcePaymentPlan::default(),
            mana_change: None,
            suspended,
        },
    )
}

fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
    input: AdvanceInput,
) -> MagicOutcome {
    let AdvanceInput {
        context,
        effects,
        mut source_plan,
        mana_change,
        suspended,
    } = input;
    let plan = match engine.plan_spell_effects(spell_object, spell, effects) {
        Ok(plan) => plan,
        Err(error) => {
            engine.in_flight = suspended;
            return faulted(error);
        }
    };
    let Some(next_index) = context.index.checked_add(1) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::ProgramEvaluation);
    };
    let next_target = context.targets.get(next_index).cloned();
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let mut prelude = StagedSpellPrelude {
        mutations: std::mem::take(&mut source_plan.mutations),
        zone_change_batches: std::mem::take(&mut source_plan.zone_change_batches),
        mana_change,
        mana_activations: std::mem::take(&mut source_plan.mana_activations),
    };
    if let Some(next_target) = next_target {
        let Some(next_player) = order::controller(engine, &next_target) else {
            engine.in_flight = suspended;
            return faulted(EngineFault::ProgramEvaluation);
        };
        let boundary = match engine.staged_spell_boundary(
            spell_object,
            plan,
            std::mem::take(&mut prelude),
            false,
        ) {
            Ok(boundary) => boundary,
            Err(error) => {
                engine.in_flight = suspended;
                return faulted(error);
            }
        };
        let answers = suspended
            .as_ref()
            .map(ResolutionAnswers::from_cursor)
            .unwrap_or_default();
        let decision = ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell_object),
            player: next_player,
            stage: InFlightStage::Payment(ordered_payment_choices(
                next_index,
                first_spell_payment(context.full_payment, context.partial_payment),
                &context.targets,
            )),
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers,
        };
        let continuation_meta = suspended.as_ref().map_or(meta, |cursor| cursor.meta);
        let outcome = engine.commit_resolution_pause(
            continuation_meta,
            RulesSource::Object(ObjectReference::Live(spell_object)),
            boundary,
            decision,
        );
        let outcome = match outcome {
            MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_) => {
                let outcome = engine.pending_payment().map_or_else(
                    || faulted(EngineFault::PaymentProjection),
                    MagicOutcome::SuspendedPayment,
                );
                if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
                    let revision = engine.state.revision;
                    if let Some(cursor) = engine.in_flight.as_mut() {
                        cursor.meta.base_revision = revision;
                        cursor.refresh_hash();
                    }
                }
                outcome
            }
            outcome => outcome,
        };
        if !outcome.accepted_payment_boundary() {
            engine.in_flight = suspended;
        }
        outcome
    } else {
        let boundary = match engine.staged_spell_boundary(spell_object, plan, prelude, true) {
            Ok(boundary) => boundary,
            Err(error) => {
                engine.in_flight = suspended;
                return faulted(error);
            }
        };
        let outcome = engine.commit_with_state_based_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(spell_object)),
            boundary,
            engine.priority_starter(),
        );
        if !outcome.accepted_payment_boundary() {
            engine.in_flight = suspended;
        }
        outcome
    }
}

fn payment_context(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PaymentContext> {
    if !choices.modes.is_empty()
        || !choices.target_groups.is_empty()
        || !choices.divisions.is_empty()
    {
        return None;
    }
    let index = usize::try_from(choices.variables.get(&TARGET_INDEX)?.get()).ok()?;
    let declined = declined_indices(choices, index)?;
    let level = choices.variables.get(&PAYMENT_LEVEL)?.get();
    let subject = engine.in_flight.as_ref()?.subject;
    match subject {
        InFlightSubject::ResolutionSpell(resolution_object)
        | InFlightSubject::ResolutionAbility(resolution_object)
            if resolution_object == object => {}
        _ => return None,
    }
    let ProgramEffect::CombatTargetPayment {
        ability,
        targets: current,
        full_payment,
        partial_payment,
        unpaid_blockers_gain_first_strike: first_strike,
        color,
    } = combat_action_effect(engine, object)?
    else {
        return None;
    };
    (level == full_payment || level == partial_payment).then_some(())?;
    if matches!(subject, InFlightSubject::ResolutionAbility(_)) {
        if !supports_ability_payment(full_payment, partial_payment, first_strike, color) {
            return None;
        }
    } else if color.is_some() || !declined.is_empty() {
        return None;
    }
    let targets = order::locked_targets(engine, choices, &current)?;
    if let InFlightSubject::ResolutionSpell(spell_object) = subject {
        let announced = &engine
            .rules_query()
            .stack_spell(spell_object)?
            .choices
            .target_groups;
        if !targets
            .iter()
            .all(|target| announced.iter().any(|group| group.targets.contains(target)))
            || !current.iter().all(|target| targets.contains(target))
        {
            return None;
        }
    }
    let target = targets.get(index)?.clone();
    let player = order::controller(engine, &target)?;
    Some(PaymentContext {
        targets,
        ability,
        index,
        level,
        full_payment,
        partial_payment,
        target,
        player,
        first_strike,
        color,
        declined,
    })
}

fn first_strike_effects(
    query: RulesQuery<'_>,
    ability: AbilityDefId,
    target: &TargetRef,
    controller: PlayerId,
) -> Vec<ProgramEffect> {
    let TargetRef::Object(attacker) = *target else {
        return Vec::new();
    };
    let Some(blockers) = query.related_objects(
        &ObjectReference::Live(attacker),
        ObjectRelationKind::CombatOpponent,
    ) else {
        return Vec::new();
    };
    blockers
        .into_iter()
        .filter_map(|blocker| {
            let ObjectReference::Live(blocker) = blocker else {
                return None;
            };
            (query.controller(blocker) == Some(controller)
                && query
                    .object_has_permanent_type(
                        blocker,
                        vizier_content_magic::PermanentType::Creature,
                    )
                    .is_ok_and(|is_creature| is_creature))
            .then_some(ProgramEffect::CreateContinuousEffect {
                resolution: None,
                ability,
                duration: vizier_rules::DurationKind::UntilEndOfTurn,
                captures: vec![ProgramCapture {
                    tag: 0,
                    value: ProgramCaptureValue::Target(TargetRef::Object(blocker)),
                }],
            })
        })
        .collect()
}

fn payment_choices(index: usize, level: i64) -> StackChoices {
    let mut choices = StackChoices::default();
    choices.variables.insert(
        TARGET_INDEX,
        CheckedI64::new(i64::try_from(index).expect("bounded target index")),
    );
    choices
        .variables
        .insert(PAYMENT_LEVEL, CheckedI64::new(level));
    choices
}

pub(in crate::game) fn ordered_payment_choices(
    index: usize,
    level: i64,
    targets: &[TargetRef],
) -> StackChoices {
    let mut choices = payment_choices(index, level);
    choices.ordered_objects = targets
        .iter()
        .map(|target| {
            let TargetRef::Object(object) = target else {
                unreachable!("verified attacker set contains only objects");
            };
            ObjectReference::Live(*object)
        })
        .collect();
    choices
}

pub(in crate::game) fn retains_ordered_payment_objects(choices: &StackChoices) -> bool {
    let Some(index) = choices
        .variables
        .get(&TARGET_INDEX)
        .and_then(|value| usize::try_from(value.get()).ok())
    else {
        return false;
    };
    index < choices.ordered_objects.len()
        && choices.variables.contains_key(&PAYMENT_LEVEL)
        && declined_indices(choices, index).is_some()
}

fn declined_indices(choices: &StackChoices, current: usize) -> Option<Vec<usize>> {
    choices
        .variables
        .range(..PAYMENT_LEVEL)
        .map(|(key, value)| {
            let index = usize::try_from(key.0.checked_sub(DECLINED_INDEX_BASE)?).ok()?;
            (index < current && value.get() == 1).then_some(index)
        })
        .collect()
}

/// Move to the next offer without publishing a rules mutation.
pub(super) fn continue_empty_offer(
    engine: &mut MagicEngine,
    player: PlayerId,
    choices: StackChoices,
    suspended: &InFlightAction,
) -> MagicOutcome {
    let mut cursor = suspended.clone();
    cursor.clear_mana_sources();
    cursor.activated_special_mana.clear();
    cursor.spent_floating.clear();
    if let Err(error) = cursor.begin_payment_for_player(player, choices) {
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

fn spell_state(engine: &MagicEngine, spell_object: ObjectId) -> Option<SpellState> {
    match &engine.state.objects().get(spell_object)?.role {
        ObjectRole::Spell(spell) => Some(spell.as_ref().clone()),
        _ => None,
    }
}

fn combat_action_effect(engine: &MagicEngine, object: ObjectId) -> Option<ProgramEffect> {
    let mut effects = match &engine.rules_query().resolution_object(object)?.role {
        ObjectRole::Spell(spell) => {
            let ability = engine.spell_ability(object)?;
            let (program, verification) = engine.pack.verified_program(spell.program)?;
            let parameters = super::resolve::spell_program_inputs(
                program,
                ability,
                &spell.choices,
                spell.controller,
            )?;
            let queries = AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::default(),
                query: engine.rules_query(),
                ability: ability.id,
                groups: &ability.targets,
                choices: &spell.choices,
                source_controller: spell.controller,
                source: ObjectReference::Live(object),
                variables: Some(&spell.choices.variables),
                settled: None,
            };
            evaluate_verified(
                &queries,
                engine.pack.ruleset(),
                program,
                verification,
                parameters,
            )
            .ok()?
        }
        ObjectRole::StackAbility(_) => {
            super::triggers::resolution_ability_effects(engine, object).ok()?
        }
        _ => return None,
    };
    (effects.len() == 1).then(|| effects.pop()).flatten()
}
