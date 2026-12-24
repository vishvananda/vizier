use super::command::{BoundaryPlan, faulted, rejected};
use super::mana::{ManaSpendKind, spend_mana};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    EffectId, EffectKind, EffectState, MagicEventKind, ManaRequirement, ObjectReference,
    RulesSource, SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE, StackChoices, TargetRef, TypedValue,
};

#[derive(Debug, Clone)]
enum EffectPaymentOutcome {
    Prevention(super::prevention::PreventionPaymentPermission),
    CancelDelayed {
        before: EffectState,
    },
    EndAuraForm {
        before: EffectState,
    },
    Companion {
        before: EffectState,
        component: crate::state::CardComponentId,
    },
}

#[derive(Debug, Clone)]
pub(super) struct EffectPaymentPermission {
    pub(super) source: RulesSource,
    pub(super) controller: vizier_core::PlayerId,
    pub(super) requirements: Vec<ManaRequirement>,
    outcome: EffectPaymentOutcome,
}

pub(super) fn payment_permission<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect: EffectId,
) -> Option<EffectPaymentPermission> {
    let engine = engine.into();
    if let Some((before, component)) = super::companion::payment(engine, effect) {
        return Some(EffectPaymentPermission {
            source: before.source.clone(),
            controller: before.controller?,
            requirements: effect_payment_requirements(3),
            outcome: EffectPaymentOutcome::Companion { before, component },
        });
    }
    if let Some(permission) = super::prevention::payment_permission(engine, effect) {
        return Some(EffectPaymentPermission {
            source: permission.source.clone(),
            controller: permission.controller,
            requirements: permission.requirements.clone(),
            outcome: EffectPaymentOutcome::Prevention(permission),
        });
    }
    if let Some((before, requirements)) = super::licid::payment(engine, effect) {
        return Some(EffectPaymentPermission {
            source: before.source.clone(),
            controller: before.controller?,
            requirements,
            outcome: EffectPaymentOutcome::EndAuraForm { before },
        });
    }
    let before = engine.effect(effect)?.clone();
    let EffectKind::DelayedTrigger(delayed) = &before.kind else {
        return None;
    };
    let cost = u32::try_from(delayed.cancellation_cost?.get())
        .ok()
        .filter(|cost| *cost > 0)?;
    if !engine.duration_active(&before.duration) {
        return None;
    }
    Some(EffectPaymentPermission {
        source: before.source.clone(),
        controller: super::schedule::cancellation_payer(&before)?,
        requirements: effect_payment_requirements(cost),
        outcome: EffectPaymentOutcome::CancelDelayed { before },
    })
}

pub(super) fn payment_action_label(permission: &EffectPaymentPermission) -> &'static str {
    match &permission.outcome {
        EffectPaymentOutcome::Prevention(_) => "Pay to prevent damage",
        EffectPaymentOutcome::EndAuraForm { .. } => "Pay to end Aura form",
        EffectPaymentOutcome::CancelDelayed { .. } => "Pay to cancel delayed effect",
        EffectPaymentOutcome::Companion { .. } => "Put companion into hand",
    }
}

impl MagicEngine {
    pub(super) fn begin_effect_payment_special_action(
        &mut self,
        meta: MagicCommandMeta,
        effect: EffectId,
    ) -> MagicOutcome {
        if self.priority_holder() != Some(meta.player) {
            return rejected(CommandRejection::NoPriority);
        }
        let Some(permission) = payment_permission(self.rules_query(), effect) else {
            return rejected(CommandRejection::UnknownAbility);
        };
        if permission.controller != meta.player {
            return rejected(CommandRejection::UnknownAbility);
        }
        let subject = super::in_flight::InFlightSubject::SpecialAction(effect);
        let requirements = permission.requirements.clone();
        let player = self.player(meta.player).expect("validated player");
        let permissions = self.mana_spend_permissions_for_subject(meta.player, subject);
        let pool_can_pay = spend_mana(
            &player.mana,
            &requirements,
            &ManaSpendKind::Other,
            &permissions,
            self.unlimited_mana_for(meta.player),
        )
        .is_some();
        if !pool_can_pay
            && self
                .auto_pay_plan_for_subject_with_selected(meta.player, subject, &requirements, &[])
                .is_none()
        {
            return rejected(CommandRejection::CannotPay);
        }
        if self.subject_cost_is_free(meta.player, subject, &StackChoices::default()) {
            self.finish_effect_payment_special_action_with_sources(meta, effect, &[])
        } else {
            self.suspend_subject_for_payment(meta, subject, &StackChoices::default())
        }
    }

    pub(super) fn finish_effect_payment_special_action_with_sources(
        &mut self,
        meta: MagicCommandMeta,
        effect: EffectId,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        let suspended = self.in_flight.take();
        if let Some(value) = &suspended
            && (!super::command::same_transaction(value.meta, meta)
                || value.subject != super::in_flight::InFlightSubject::SpecialAction(effect))
        {
            self.in_flight = suspended;
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let Some(permission) = payment_permission(self.rules_query(), effect) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownAbility);
        };
        if permission.controller != meta.player {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownAbility);
        }
        let requirements = permission.requirements.clone();
        let Some(player) = self.player(meta.player) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownPlayer);
        };
        let before_mana = player.mana.clone();
        let unlimited = self.unlimited_mana_for(meta.player);
        // Only the floating mana the payer chose is spent, with what the
        // chosen sources make; the rest stays in the pool.
        let crate::game::mana_floating::Floating {
            chosen: floating_chosen,
            kept: floating_kept,
        } = self.floating_for(suspended.as_ref(), meta.player);
        let mut payable_mana = floating_chosen;
        let subject = super::in_flight::InFlightSubject::SpecialAction(effect);
        let special_sources = suspended
            .as_ref()
            .map_or(&[][..], |value| value.activated_special_mana.as_slice());
        let source_plan = match self.source_activation_plan_for_subject(
            meta.player,
            subject,
            sources,
            special_sources,
            suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
            &mut payable_mana,
        ) {
            Ok(plan) => plan,
            Err(code) => {
                self.in_flight = suspended;
                return rejected(code);
            }
        };
        let permissions = self.mana_spend_permissions_for_subject(meta.player, subject);
        let Some(payment) = spend_mana(
            &payable_mana,
            &requirements,
            &ManaSpendKind::Other,
            &permissions,
            unlimited,
        ) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        };
        let outcome = match &permission.outcome {
            EffectPaymentOutcome::Prevention(prevention) => {
                let Ok(effect_ids) = self
                    .state
                    .effects()
                    .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
                else {
                    self.in_flight = suspended;
                    return faulted(EngineFault::EffectIdentity);
                };
                let Some(shield_id) = effect_ids.first().copied() else {
                    self.in_flight = suspended;
                    return faulted(EngineFault::EffectIdentity);
                };
                let event = if prevention.source_only {
                    let shield = self.rules_query().effects().find_map(|(effect, value)| {
                        let EffectKind::Prevention(shield) = &value.kind else {
                            return None;
                        };
                        if value.source != prevention.source
                            || value.program != prevention.program
                            || shield.predicate != Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE)
                        {
                            return None;
                        }
                        let target_matches = match (&prevention.target, value.captured.as_slice()) {
                            (
                                TargetRef::Object(target),
                                [TypedValue::Object(ObjectReference::Live(captured))],
                            ) => target == captured,
                            (TargetRef::Player(target), [TypedValue::Player(captured)]) => {
                                target == captured
                            }
                            _ => false,
                        };
                        target_matches.then(|| (effect, value.clone()))
                    });
                    let Some((effect, before)) = shield else {
                        self.in_flight = suspended;
                        return rejected(CommandRejection::UnknownAbility);
                    };
                    Ok(MagicEventKind::EffectRemoved {
                        effect,
                        before: Box::new(before),
                    })
                } else {
                    super::prevention::shield_event_from_source(
                        self.rules_query(),
                        shield_id,
                        prevention.source.clone(),
                        meta.player,
                        prevention.program,
                        &prevention.target,
                        prevention.amount,
                    )
                };
                match event {
                    Ok(event) => event,
                    Err(code) => {
                        self.in_flight = suspended;
                        return faulted(code);
                    }
                }
            }
            EffectPaymentOutcome::Companion { before, .. }
            | EffectPaymentOutcome::EndAuraForm { before }
            | EffectPaymentOutcome::CancelDelayed { before } => MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(before.clone()),
            },
        };
        let mut after = vec![
            MagicEventKind::ManaChanged {
                game: self.state.active_game_id(),
                player: meta.player,
                before: before_mana,
                after: floating_kept.into_iter().chain(payment.remaining).collect(),
            },
            outcome,
        ];
        if matches!(
            &permission.outcome,
            EffectPaymentOutcome::Prevention(prevention) if prevention.source_only
        ) {
            let Some(before) = self.rules_query().effect(effect).cloned() else {
                self.in_flight = suspended;
                return faulted(EngineFault::EffectIdentity);
            };
            after.push(MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(before),
            });
        }
        if let EffectPaymentOutcome::EndAuraForm { before } = &permission.outcome
            && let RulesSource::Object(source) = &before.source
        {
            after.extend(super::reconfigure::detach_events(self, source));
        }
        after.push(self.reset_priority_mutation(meta.player));
        super::mana_damage::retain_cursor(self, &source_plan.mana_activations, suspended.as_ref());
        let mut plan = BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: source_plan.mutations,
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: source_plan.zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: source_plan.mana_activations,
        };
        if let EffectPaymentOutcome::Companion { component, .. } = permission.outcome
            && let Err(code) =
                super::companion::complete_plan(self, meta.player, component, &mut plan)
        {
            self.in_flight = suspended;
            return faulted(code);
        }
        let outcome = self.commit_plan(meta, permission.source, plan);
        if outcome.refused() {
            self.in_flight = suspended;
        }
        outcome
    }
}

pub(super) fn effect_payment_requirements(cost: u32) -> Vec<ManaRequirement> {
    vec![ManaRequirement::Generic(i64::from(cost).into())]
}
