use super::prevention_infect as infect;
use super::query::RulesQuery;
use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{
    CounterKind, ProgramId, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource, StaticRestriction,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

use super::{
    DamageAffected, DamageInterception, DamageInterceptionKind, DamageInterceptionOption,
    EngineFault, MagicEngine,
};
use crate::state::{
    ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE, CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE,
    CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE, COMBAT_DAMAGE_PREVENTION_PREDICATE,
    CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE, DAMAGE_PREVENTION_REPLACEMENT_CLASS,
    DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE, DamageEvent, DamagePreventionResult, DamageRecipient,
    DamageSourceAssignment, EffectId, EffectKind, EffectState,
    FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE,
    FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE, LOCKED_DAMAGE_PREVENTION_PREDICATE,
    MagicEventKind, ManaRequirement, OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    OBJECT_DAMAGE_PREVENTION_PREDICATE, ObjectReference, ObjectRole, PredicateId, PreventionEffect,
    RuleTag, RulesSource, SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE,
    TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE, TargetRef, TypedValue,
};

#[path = "prevention_attached_redirection.rs"]
mod attached_redirection;
#[path = "prevention_creature_redirection.rs"]
mod creature_redirection;
#[path = "prevention_damage_redirection.rs"]
mod damage_redirection;
#[path = "prevention_damage_rule.rs"]
mod damage_rule;
#[path = "prevention_deathtouch.rs"]
mod deathtouch;
#[path = "prevention_source_characteristics.rs"]
mod source_characteristics;
#[path = "prevention_target_chosen_source.rs"]
mod target_chosen_source;
#[path = "prevention_unblocked_redirection.rs"]
mod unblocked_redirection;

#[cfg(test)]
pub(super) use source_characteristics::tests::{
    filtered_prevention_checks_current_and_last_known_source_properties,
    filtered_prevention_rejects_invalid_operand_tags_and_masks,
};

pub(super) const PREVENTION_PAYMENT_ACTION_RULE: RuleTag = RuleTag(116_002);

pub(super) struct ChosenSourceShield {
    pub source: ObjectReference,
    pub predicate: PredicateId,
    pub extra: Option<TypedValue>,
    pub filter: crate::state::ChosenSourceFilter,
}

/// The end-step counter rider a prevention shield created beside itself, found
/// by the resolution that created both: same source object, controller, flow,
/// locked recipient, and a later creation timestamp.
pub(super) fn counter_rider_marker<'a>(
    query: RulesQuery<'a>,
    prevention: &EffectState,
) -> Option<(EffectId, &'a EffectState)> {
    let target = prevention.captured.first()?;
    query.effects().find(|(_, effect)| {
        effect.source == prevention.source
            && effect.controller == prevention.controller
            && effect.flow == prevention.flow
            && effect.created_at >= prevention.created_at
            && matches!(
                &effect.kind,
                EffectKind::DelayedTrigger(delayed)
                    if delayed.event_kind == COUNTER_RIDER_SCHEDULE
            )
            && effect.captured.len() == 2
            && effect.captured.first() == Some(target)
            && matches!(effect.captured.get(1), Some(TypedValue::Integer(_)))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DamageResolution {
    Complete {
        damage: Option<DamageEvent>,
        mutations: Vec<MagicEventKind>,
    },
    Choice(DamageOrderChoice),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DamageOrderChoice {
    pub proposal: DamageEvent,
    pub choices: Vec<DamageInterception>,
    pub affected: DamageAffected,
    pub player: PlayerId,
    pub options: Vec<DamageInterceptionOption>,
    pub progress: Box<crate::state::DamagePreventionProgress>,
}

#[derive(Debug, Clone)]
struct PreventionCandidate {
    interception: DamageInterception,
    affected: DamageAffected,
    priority: crate::state::ReplacementClassId,
    kind: DamageInterceptionKind,
    source: Option<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PreventionPaymentPermission {
    pub source: RulesSource,
    pub controller: PlayerId,
    pub program: ProgramId,
    pub target: TargetRef,
    pub cost: u32,
    pub requirements: Vec<ManaRequirement>,
    pub source_only: bool,
    pub amount: i64,
}

#[path = "prevention_application.rs"]
mod application;
#[path = "prevention_creation.rs"]
mod creation;
#[path = "prevention_described.rs"]
pub(in crate::game) mod described;
#[path = "prevention_interception.rs"]
mod interception;
#[path = "prevention_progress.rs"]
mod progress;
pub(super) use creation::{
    COUNTER_RIDER_SCHEDULE, CounterRiderRequest, ShieldEventRequest, SourceCombatDamagePayment,
    attacking_creatures_without_flying_shield_event, chosen_source_redirection_event,
    chosen_source_redirection_to_target_event, chosen_source_shield_event,
    combat_damage_shield_event, counter_rider_event, damage_redirection_to_player_event,
    flying_creature_shield_event, object_combat_damage_shield_event, object_damage_shield_event,
    payment_permission, payment_permission_event, shield_event, shield_event_from_source,
    shield_event_from_source_with_rider, source_combat_damage_payment_permission_event,
    source_combat_damage_shield_event, stack_ability_combat_damage_shield_event,
    stack_ability_object_combat_damage_shield_event,
    stack_ability_source_combat_damage_payment_permission_event,
    stack_ability_source_combat_damage_shield_event, trigger_shield_event,
    trigger_shield_event_with_counter_rider,
};

impl MagicEngine {
    pub(super) fn damage_after_prevention(
        &self,
        damage: DamageEvent,
    ) -> Result<DamageResolution, EngineFault> {
        self.damage_after_prevention_in(self.rules_query(), damage)
    }

    pub(super) fn damage_after_prevention_in(
        &self,
        query: RulesQuery<'_>,
        damage: DamageEvent,
    ) -> Result<DamageResolution, EngineFault> {
        let choices = self.retained_damage_choices(&damage)?;
        let progress = self.in_flight.as_ref().and_then(|cursor| {
            match cursor.evaluation.as_ref()?.requests.front()? {
                crate::state::EvaluationRequest::Damage(request) => request.progress.as_deref(),
                _ => None,
            }
        });
        if let Some(progress) = progress {
            query.damage_with_progress(damage, &choices, Some(progress.clone()))
        } else {
            query.damage_after_prevention(damage, &choices)
        }
    }

    fn retained_damage_choices(
        &self,
        proposal: &DamageEvent,
    ) -> Result<Vec<DamageInterception>, EngineFault> {
        let Some(in_flight) = &self.in_flight else {
            return Ok(Vec::new());
        };
        if in_flight.address != self.state.active_flow_address() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        match &in_flight.stage {
            super::in_flight::InFlightStage::DamageOrder {
                proposal: retained,
                choices,
                ..
            } => (retained == proposal)
                .then(|| choices.clone())
                .ok_or(EngineFault::InvalidInFlightCursor),
            _ => Ok(Vec::new()),
        }
    }
}

impl RulesQuery<'_> {
    pub(super) fn plan_prevention_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: super::evaluator::ProgramEffect,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        use super::evaluator::ProgramEffect;
        match effect {
            ProgramEffect::CombatShield => self.plan_combat_shield(spell_object, spell, plan),
            ProgramEffect::PreventControllerDamageFromFlyingCreatures => {
                let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
                plan.mutations.push(flying_creature_shield_event(
                    self,
                    effect_id,
                    RulesSource::Object(ObjectReference::Live(spell_object)),
                    spell.controller,
                    spell.program,
                ));
                Ok(())
            }
            ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { player } => {
                let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
                plan.mutations
                    .push(attacking_creatures_without_flying_shield_event(
                        self,
                        effect_id,
                        RulesSource::Object(ObjectReference::Live(spell_object)),
                        player,
                        spell.program,
                    ));
                Ok(())
            }
            ProgramEffect::CreateDamageEffect(request) => {
                if let Some(event) = described::creation_event(
                    *self,
                    &mut plan.effect_ids,
                    &ObjectReference::Live(spell_object),
                    spell.controller,
                    (
                        spell.program,
                        self.resolving_spell_ability(spell_object)
                            .map(|ability| ability.id),
                    ),
                    &request,
                )? {
                    plan.mutations.push(event);
                }
                Ok(())
            }
            ProgramEffect::CreateObjectDamagePrevention { target } => {
                let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
                plan.mutations.push(object_damage_shield_event(
                    self,
                    effect_id,
                    RulesSource::Object(ObjectReference::Live(spell_object)),
                    spell.controller,
                    spell.program,
                    &target,
                )?);
                Ok(())
            }
            ProgramEffect::CreateObjectCombatDamagePrevention { target } => {
                self.plan_object_combat_damage_shield(spell_object, spell, &target, plan)
            }
            ProgramEffect::CreateSourceCombatDamagePrevention { target } => {
                self.plan_source_combat_damage_shield(spell_object, spell, &target, plan)
            }
            ProgramEffect::CreatePreventionPaymentPermission {
                target,
                cost,
                color,
                colored_cost,
                source_only,
                amount,
            } => {
                if source_only {
                    let payment = SourceCombatDamagePayment {
                        target,
                        generic_cost: cost,
                        color: color.ok_or(EngineFault::ProgramEvaluation)?,
                        colored_cost,
                        amount,
                    };
                    self.plan_source_combat_damage_payment_permission(
                        spell_object,
                        spell,
                        &payment,
                        plan,
                    )
                } else if color.is_none() && colored_cost == 0 {
                    self.plan_prevention_payment_permission(
                        spell_object,
                        spell,
                        &target,
                        cost,
                        amount,
                        plan,
                    )
                } else {
                    Err(EngineFault::ProgramEvaluation)
                }
            }
            _ => Err(EngineFault::InvalidResolutionEffect),
        }
    }

    fn plan_combat_shield(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(combat_damage_shield_event(
            self,
            effect_id,
            spell_object,
            spell,
        ));
        Ok(())
    }

    fn plan_object_combat_damage_shield(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(object_combat_damage_shield_event(
            self,
            effect_id,
            spell_object,
            spell,
            target,
        )?);
        Ok(())
    }

    fn plan_source_combat_damage_shield(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(source_combat_damage_shield_event(
            self,
            effect_id,
            spell_object,
            spell,
            target,
        )?);
        Ok(())
    }

    fn plan_prevention_payment_permission(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        cost: u32,
        amount: i64,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(payment_permission_event(
            self,
            effect_id,
            spell_object,
            spell,
            target,
            cost,
            amount,
        )?);
        Ok(())
    }

    fn plan_source_combat_damage_payment_permission(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        payment: &SourceCombatDamagePayment,
        plan: &mut super::resolve::SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let shield_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(source_combat_damage_shield_event(
            self,
            shield_id,
            spell_object,
            spell,
            &payment.target,
        )?);
        let permission_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations
            .push(source_combat_damage_payment_permission_event(
                self,
                permission_id,
                spell_object,
                spell,
                payment,
            )?);
        Ok(())
    }

    pub(super) fn damage_after_prevention(
        &self,
        damage: DamageEvent,
        retained_choices: &[DamageInterception],
    ) -> Result<DamageResolution, EngineFault> {
        self.damage_with_progress(damage, retained_choices, None)
    }

    pub(super) fn damage_with_progress(
        &self,
        proposal: DamageEvent,
        retained_choices: &[DamageInterception],
        progress: Option<crate::state::DamagePreventionProgress>,
    ) -> Result<DamageResolution, EngineFault> {
        let proposal = if self.pack.has_deathtouch() || self.has_effects() {
            deathtouch::mark(self, proposal)
        } else {
            proposal
        };
        let proposal = if self.pack.has_infect_or_wither() || self.has_effects() {
            infect::mark(self, proposal)
        } else {
            proposal
        };
        let mut progress = if let Some(progress) = progress {
            if !progress.is_valid() {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            progress
        } else {
            let protected = self.prevent_protected_damage(proposal.clone())?;
            // Protection currently runs before the shared replacement driver.
            // Until it carries occurrence lineage, do not silently apply a
            // multiplier after protection has changed the proposed event.
            if protected.as_ref() != Some(&proposal)
                && self.live_static_restrictions()?.iter().any(|rule| {
                    rule.restriction == StaticRestriction::DoubleDamageFromControlledOddManaSources
                })
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            let Some(damage) = protected else {
                return Ok(DamageResolution::Complete {
                    damage: None,
                    mutations: Vec::new(),
                });
            };
            crate::state::DamagePreventionProgress::new(damage)
        };
        let before_refresh = progress.damage.clone();
        progress::refresh(self, &mut progress)?;
        if before_refresh != progress.damage
            && progress
                .consumed
                .iter()
                .any(|key| matches!(key, DamageInterception::StaticAbilityForOccurrence { .. }))
        {
            // Refresh can remove/rebind recipients; without lineage those
            // changes would make a previously retained ordinal name another hit.
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let mut applied = progress.choices_applied;
        let pending = vizier_engine::damage_interception::resume(
            &mut interception::Rules {
                query: self,
                progress: &mut progress,
            },
            retained_choices,
            &mut applied,
        )?;
        let choice_index =
            usize::try_from(applied).map_err(|_| EngineFault::InvalidInFlightCursor)?;
        if let Some(pending) = pending {
            progress
                .damage
                .assignments
                .retain(|assignment| !assignment.recipients.is_empty());
            progress.choices_applied =
                u32::try_from(choice_index).map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let candidates: Vec<_> = pending.candidates.iter().collect();
            return Ok(DamageResolution::Choice(DamageOrderChoice {
                proposal,
                choices: retained_choices[..choice_index].to_vec(),
                affected: pending.affected,
                player: self.damage_choice_player_for_candidates(pending.affected, &candidates)?,
                options: damage_options(candidates),
                progress: Box::new(progress),
            }));
        }
        let mut mutations = if progress.effects.is_empty()
            && progress.counter_changes.is_empty()
            && progress.life_gains.is_empty()
        {
            Vec::new()
        } else {
            progress::finish(self, &progress)?
        };
        if !progress.damage.prevention.is_empty() || !progress.consumed.is_empty() {
            damage_rule::record_bodies(*self, &progress, &mut mutations)?;
        }
        let mut damage = if self.pack.has_infect_or_wither() || self.has_effects() {
            infect::mark(self, progress.damage)
        } else {
            progress.damage
        };
        damage
            .assignments
            .retain(|assignment| !assignment.recipients.is_empty());
        let reveals = if self
            .magic_state()
            .has_face_down_rule(super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
        {
            super::face_down_cast::damage_reveals(*self, &damage)
        } else {
            Vec::new()
        };
        for reveal in &reveals {
            let MagicEventKind::FaceStateChanged { object, .. } = reveal else {
                return Err(EngineFault::EventApply);
            };
            for assignment in &mut damage.assignments {
                if assignment.source == crate::state::ObjectReference::Live(*object) {
                    // The fight or assignment fixed the amount; dealing the
                    // damage reads the source's face-up damage abilities.
                    assignment.deathtouch = false;
                    assignment.infect = None;
                }
            }
        }
        let damage = self.with_face_reveals(&reveals, |query| {
            if !reveals.is_empty() {
                damage = infect::mark(&query, deathtouch::mark(&query, damage));
            }
            infect::capture_recipients(&query, &mut damage)?;
            Ok(damage)
        })?;
        for reveal in reveals {
            let MagicEventKind::FaceStateChanged { object, .. } = &reveal else {
                return Err(EngineFault::EventApply);
            };
            let id = *object;
            mutations.push(reveal);
            super::face_down_cast::record_replacement_actor(*self, id, &mut mutations);
        }
        let keep_event = !damage.assignments.is_empty() || !damage.prevention.is_empty();
        Ok(DamageResolution::Complete {
            damage: keep_event.then_some(damage),
            mutations,
        })
    }

    fn prevention_candidates(
        &self,
        damage: &DamageEvent,
        consumed: &BTreeSet<DamageInterception>,
        counter_changes: &CounterChanges,
    ) -> Result<Vec<PreventionCandidate>, EngineFault> {
        let original_damage = damage;
        let interceptable = super::damage_interception_policy::interceptable(self, damage)?;
        let damage = interceptable.as_ref();
        let preventable = if self.pack.forbids_damage_prevention() || self.has_effects() {
            super::damage_prevention_prohibition::preventable(self, damage)
        } else {
            std::borrow::Cow::Borrowed(damage)
        };
        let mut candidates = Vec::new();
        // A shared amount that is being divided asks for its next part first.
        if let Some(id) = described::split::unfinished(consumed) {
            let effect = self.effect(id).ok_or(EngineFault::InvalidInFlightCursor)?;
            return described::split::offers(self, damage, (id, effect), consumed)?
                .ok_or(EngineFault::InvalidInFlightCursor);
        }
        if !self.magic_state().effects().is_empty() {
            for (id, effect) in self.effects() {
                let interception = DamageInterception::Effect(id);
                if consumed.contains(&interception) || !self.duration_active(&effect.duration) {
                    continue;
                }
                match &effect.kind {
                EffectKind::Prevention(prevention)
                    if prevention.proposal_kind == ProposalKind::Damage
                        && prevention.shield > CheckedI64::ZERO =>
                {
                    // A created effect states by itself what a rule against
                    // prevention stops.
                    let general = described::is_general(effect);
                    let reached = if general {
                        if described::counts_unpreventable(self, effect)? {
                            original_damage
                        } else {
                            damage
                        }
                    } else {
                        preventable.as_ref()
                    };
                    if general
                        && let Some(offers) =
                            described::split::offers(self, reached, (id, effect), consumed)?
                    {
                        candidates.extend(offers);
                        continue;
                    }
                    let Some(affected) = prevention_affected(self, reached, effect, prevention)?
                        .into_iter()
                        .find(|affected| {
                            general || !self.damage_interception_restricted(*affected)
                        })
                    else {
                        continue;
                    };
                    candidates.push(PreventionCandidate {
                        interception,
                        affected,
                        priority: prevention.priority,
                        kind: if general {
                            described::kind(self, effect)?
                        } else {
                            DamageInterceptionKind::Prevention
                        },
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(crate::state::ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE) =>
                {
                    let Some(affected) = attached_redirection::affected(self, damage, effect)
                        .filter(|affected| !self.damage_interception_restricted(*affected))
                    else {
                        continue;
                    };
                    attached_redirection::candidates(self, damage, effect, affected, &mut candidates)?;
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE) =>
                {
                    let Some(affected) = redirection_affected(damage, effect)
                        .filter(|affected| !self.damage_interception_restricted(*affected))
                    else {
                        continue;
                    };
                    candidates.push(PreventionCandidate {
                        interception,
                        affected,
                        priority: replacement.priority,
                        kind: DamageInterceptionKind::Redirection,
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(crate::state::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE) =>
                {
                    let Some(redirection) = self.created_unblocked_redirection(effect) else {
                        continue;
                    };
                    if !self.unblocked_redirection_applies(damage, redirection)? {
                        continue;
                    }
                    candidates.push(PreventionCandidate {
                        interception,
                        affected: DamageAffected::Player(redirection.0),
                        priority: replacement.priority,
                        kind: DamageInterceptionKind::Redirection,
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && matches!(
                            replacement.predicate,
                            Some(
                                CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
                                    | TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
                            )
                        ) =>
                {
                    let Some(affected) = damage_redirection::affected(self, damage, effect)
                        .filter(|affected| !self.damage_interception_restricted(*affected))
                    else {
                        continue;
                    };
                    candidates.push(PreventionCandidate {
                        interception,
                        affected,
                        priority: replacement.priority,
                        kind: DamageInterceptionKind::Redirection,
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE) =>
                {
                    let Some(affected) = reflection_affected(damage, effect)
                        .filter(|affected| !self.damage_interception_restricted(*affected))
                    else {
                        continue;
                    };
                    candidates.push(PreventionCandidate {
                        interception,
                        affected,
                        priority: replacement.priority,
                        kind: DamageInterceptionKind::Redirection,
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE) =>
                {
                    let Some(affected) = damage_redirection_to_player_affected(damage, effect)
                        .filter(|affected| !self.damage_interception_restricted(*affected))
                    else {
                        continue;
                    };
                    candidates.push(PreventionCandidate {
                        interception,
                        affected,
                        priority: replacement.priority,
                        kind: DamageInterceptionKind::Redirection,
                        source: live_rules_source(&effect.source),
                    });
                }
                EffectKind::Replacement(replacement)
                    if replacement.proposal_kind == ProposalKind::Damage
                        && replacement.predicate
                            == Some(CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE) =>
                {
                    self.add_creature_damage_redirection_candidates(
                        &mut candidates,
                        damage,
                        consumed,
                        id,
                        effect,
                        replacement,
                    )?;
                }
                EffectKind::Continuous(_)
                | EffectKind::Replacement(_)
                | EffectKind::Prevention(_)
                | EffectKind::Query(_)
                | EffectKind::DelayedTrigger(_)
                | EffectKind::Scheduled(_) => {}
            }
            }
        }
        self.add_static_prevention_candidates(
            &mut candidates,
            (original_damage, damage),
            consumed,
        )?;
        self.add_counter_backed_prevention_candidates(
            &mut candidates,
            original_damage,
            consumed,
            counter_changes,
        )?;
        candidates.sort_by_key(|candidate| {
            (
                candidate.priority,
                candidate.affected,
                candidate.interception,
            )
        });
        Ok(candidates)
    }

    fn add_counter_backed_prevention_candidates(
        &self,
        candidates: &mut Vec<PreventionCandidate>,
        damage: &DamageEvent,
        consumed: &BTreeSet<DamageInterception>,
        counter_changes: &CounterChanges,
    ) -> Result<(), EngineFault> {
        let mut seen = BTreeSet::new();
        for object in damage.assignments.iter().flat_map(|assignment| {
            assignment
                .recipients
                .iter()
                .filter_map(|recipient| match recipient {
                    DamageRecipient::Object { object, amount } if *amount > CheckedI64::ZERO => {
                        Some(*object)
                    }
                    DamageRecipient::Player { .. } | DamageRecipient::Object { .. } => None,
                })
        }) {
            if !seen.insert(object) {
                continue;
            }
            let Some(object_state) = self.object(object) else {
                continue;
            };
            if !matches!(object_state.role, ObjectRole::Permanent(_)) {
                continue;
            }
            // A shield counter also applies to damage that cannot be
            // prevented, which removes the counter (CR 615.12).
            let shield = DamageInterception::ShieldCounter { object };
            if !consumed.contains(&shield)
                && super::counter_replacement::has(*self, object, CounterKind::Shield)
            {
                candidates.push(PreventionCandidate {
                    interception: shield,
                    affected: DamageAffected::Object(object),
                    priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                    kind: DamageInterceptionKind::Prevention,
                    source: Some(object),
                });
            }
            let current = self
                .current_characteristics(object)
                .map_err(|_| EngineFault::Characteristics)?;
            for (ability, counter) in self
                .pack
                .counter_backed_self_preventions(&current.abilities)
            {
                let interception = DamageInterception::CounterBacked {
                    object,
                    ability,
                    counter,
                };
                let remaining = counter_changes.get(&(object, counter)).map_or_else(
                    || {
                        object_state
                            .counters
                            .get(&counter)
                            .copied()
                            .unwrap_or(CheckedI64::ZERO)
                    },
                    |(_, after)| *after,
                );
                if !consumed.contains(&interception) && remaining > CheckedI64::ZERO {
                    if self.damage_interception_restricted(DamageAffected::Object(object)) {
                        continue;
                    }
                    candidates.push(PreventionCandidate {
                        interception,
                        affected: DamageAffected::Object(object),
                        priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                        kind: DamageInterceptionKind::Prevention,
                        source: Some(object),
                    });
                }
            }
        }
        Ok(())
    }

    fn add_static_prevention_candidates(
        &self,
        candidates: &mut Vec<PreventionCandidate>,
        (original, damage): (&DamageEvent, &DamageEvent),
        consumed: &BTreeSet<DamageInterception>,
    ) -> Result<(), EngineFault> {
        for restriction in self.live_static_restrictions()?.iter() {
            if let StaticRestriction::DamageRule(rule) = &restriction.restriction {
                damage_rule::candidates(
                    *self,
                    candidates,
                    (original, damage),
                    consumed,
                    (restriction.source, restriction.program),
                    rule,
                )?;
                continue;
            }
            if restriction.restriction == StaticRestriction::RedirectUnblockedCombatDamageToSource {
                let interception = DamageInterception::StaticAbility {
                    source: restriction.source,
                    program: restriction.program,
                };
                let Some(redirection) = self.standing_unblocked_redirection(restriction.source)
                else {
                    continue;
                };
                if !consumed.contains(&interception)
                    && self.unblocked_redirection_applies(damage, redirection)?
                {
                    candidates.push(PreventionCandidate {
                        interception,
                        affected: DamageAffected::Player(redirection.0),
                        priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                        kind: DamageInterceptionKind::Redirection,
                        source: Some(restriction.source),
                    });
                }
                continue;
            }
            let StaticRestriction::DamageInterception {
                source,
                recipient,
                condition,
                outcome,
            } = &restriction.restriction
            else {
                continue;
            };
            // These rules change the results of damage once the source,
            // amount and final recipient are known (120.4c).
            if matches!(
                outcome,
                StaticDamageOutcome::ControllerLifeFloor { .. } | StaticDamageOutcome::AsInfect
            ) {
                continue;
            }
            let interception = DamageInterception::StaticAbility {
                source: restriction.source,
                program: restriction.program,
            };
            if consumed.contains(&interception)
                || !self.static_damage_condition_active(restriction.source, *condition)?
            {
                continue;
            }
            let reached = if matches!(outcome, StaticDamageOutcome::Prevent) {
                &*super::damage_prevention_prohibition::preventable(self, damage)
            } else {
                damage
            };
            let Some(affected) = self.static_damage_affected(
                reached,
                restriction.source,
                source,
                *recipient,
                *condition,
                *outcome,
            )?
            else {
                continue;
            };
            if self.damage_interception_restricted(affected) {
                continue;
            }
            candidates.push(PreventionCandidate {
                interception,
                affected,
                priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                kind: match outcome {
                    StaticDamageOutcome::RedirectToSource
                    | StaticDamageOutcome::RedirectToAttachedObject
                    | StaticDamageOutcome::RedirectToAttachedObjectController
                    | StaticDamageOutcome::RedirectToSourceController => {
                        DamageInterceptionKind::Redirection
                    }
                    StaticDamageOutcome::Prevent
                    | StaticDamageOutcome::ColorlessSourceForColors { .. } => {
                        DamageInterceptionKind::Prevention
                    }
                    StaticDamageOutcome::ControllerLifeFloor { .. }
                    | StaticDamageOutcome::AsInfect => unreachable!(),
                },
                source: Some(restriction.source),
            });
        }
        Ok(())
    }

    fn damage_interception_restricted(&self, affected: DamageAffected) -> bool {
        matches!(
            affected,
            DamageAffected::Object(object)
                if super::rule_query_effect::restricts_object(
                    self,
                    super::rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT,
                    object,
                )
        )
    }

    fn interceptions_equivalent(
        &self,
        left: &PreventionCandidate,
        right: &PreventionCandidate,
    ) -> bool {
        if let (
            DamageInterception::EffectForObject { object: left, .. },
            DamageInterception::EffectForObject { object: right, .. },
        ) = (left.interception, right.interception)
            && left != right
        {
            return false;
        }
        let ((DamageInterception::Effect(left_effect), DamageInterception::Effect(right_effect))
        | (
            DamageInterception::EffectForObject {
                effect: left_effect,
                ..
            },
            DamageInterception::EffectForObject {
                effect: right_effect,
                ..
            },
        )) = (left.interception, right.interception)
        else {
            return false;
        };
        let Some((left, right)) = self.effect(left_effect).zip(self.effect(right_effect)) else {
            return false;
        };
        if left_effect != right_effect
            && matches!(&left.kind, EffectKind::Replacement(replacement)
                if replacement.predicate == Some(DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE))
        {
            return false;
        }
        left.game == right.game
            && left.flow == right.flow
            && left.source == right.source
            && left.controller == right.controller
            && left.duration == right.duration
            && left.program == right.program
            && left.kind == right.kind
            && left.captured == right.captured
    }

    pub(super) fn damage_choice_player(
        &self,
        affected: DamageAffected,
    ) -> Result<PlayerId, EngineFault> {
        match affected {
            DamageAffected::Player(player) => self
                .player(player)
                .is_some()
                .then_some(player)
                .ok_or(EngineFault::ProgramEvaluation),
            DamageAffected::Object(object) => self
                .controller(object)
                .or_else(|| self.owner(object))
                .ok_or(EngineFault::ProgramEvaluation),
        }
    }

    fn apply_prevention_candidate(
        &self,
        damage: &mut DamageEvent,
        candidate: &PreventionCandidate,
        mutations: &mut Vec<MagicEventKind>,
        life_gains: &mut BTreeMap<PlayerId, CheckedI64>,
        counter_changes: &mut CounterChanges,
        consumed: &mut BTreeSet<DamageInterception>,
    ) -> Result<(), EngineFault> {
        match candidate.interception {
            DamageInterception::Effect(effect) => {
                // A shield passes over damage that can't be prevented. A
                // created effect of a general form tests that itself.
                let shield = self.effect(effect).is_some_and(|held| {
                    matches!(held.kind, EffectKind::Prevention(_)) && !described::is_general(held)
                });
                if shield {
                    super::damage_prevention_prohibition::around(self, damage, |damage| {
                        self.apply_persisted_prevention(damage, effect, None, mutations, life_gains)
                    })
                } else {
                    let shares = self.completed_shares(damage, effect, candidate, consumed)?;
                    self.apply_persisted_prevention(damage, effect, shares, mutations, life_gains)
                }
            }
            DamageInterception::EffectPart { effect, .. } => {
                // The effect applies when its last part has a share.
                let Some(shares) = self.completed_shares(damage, effect, candidate, consumed)?
                else {
                    return Ok(());
                };
                self.apply_persisted_prevention(damage, effect, Some(shares), mutations, life_gains)
            }
            DamageInterception::EffectForObject { effect, object } => {
                if self.effect(effect).is_some_and(|effect| matches!(&effect.kind,
                    EffectKind::Replacement(replacement) if replacement.predicate == Some(crate::state::ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE)
                )) {
                    return attached_redirection::apply_selected(self, damage, effect, object, mutations);
                }
                self.apply_creature_damage_redirection(damage, effect, object)?;
                consumed.insert(DamageInterception::EffectForObject { effect, object });
                Ok(())
            }
            DamageInterception::DeclineForObject { effect, object } => {
                consumed.insert(DamageInterception::DeclineForObject { effect, object });
                Ok(())
            }
            DamageInterception::CounterBacked {
                object, counter, ..
            } => self.apply_counter_prevention(damage, object, counter, counter_changes),
            DamageInterception::ShieldCounter { object } => {
                super::counter_replacement::prevent_damage(self, object, damage, counter_changes)
            }
            DamageInterception::StaticAbility { source, program } => {
                self.apply_static_damage_interception(damage, source, program)
            }
            DamageInterception::StaticAbilityForOccurrence { .. } => {
                Err(EngineFault::InvalidInFlightCursor)
            }
            DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected,
            } => {
                let rule = self.live_damage_rule(source, program)?;
                damage_rule::apply(*self, damage, source, &rule, affected, counter_changes)
            }
        }
    }

    /// The shares of a divided amount, when this candidate completes them.
    fn completed_shares(
        &self,
        damage: &DamageEvent,
        effect: EffectId,
        candidate: &PreventionCandidate,
        consumed: &BTreeSet<DamageInterception>,
    ) -> Result<Option<described::split::Shares>, EngineFault> {
        let started = matches!(
            candidate.interception,
            DamageInterception::EffectPart { .. }
        ) || described::split::unfinished(consumed) == Some(effect);
        if !started {
            return Ok(None);
        }
        let held = self
            .effect(effect)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        described::split::complete(self, damage, held, consumed, candidate.interception)
    }

    fn live_damage_rule(
        &self,
        source: ObjectId,
        program: vizier_content_magic::ProgramId,
    ) -> Result<Box<vizier_content_magic::StaticDamageRule>, EngineFault> {
        self.live_static_restrictions()?
            .iter()
            .find(|live| live.source == source && live.program == program)
            .and_then(|live| {
                if let StaticRestriction::DamageRule(rule) = &live.restriction {
                    Some(rule.clone())
                } else {
                    None
                }
            })
            .ok_or(EngineFault::ProgramEvaluation)
    }

    /// A rule that changes counters also takes place for damage that can't be
    /// prevented, so no filter of unpreventable damage is around it.
    fn changes_counters(&self, interception: DamageInterception) -> Result<bool, EngineFault> {
        Ok(
            if let DamageInterception::StaticAbilityForAffected {
                source, program, ..
            } = interception
            {
                self.live_damage_rule(source, program)?.acts_beside_amount()
            } else {
                false
            },
        )
    }

    fn static_damage_condition_active(
        &self,
        source: ObjectId,
        condition: StaticDamageCondition,
    ) -> Result<bool, EngineFault> {
        Ok(match condition {
            StaticDamageCondition::Always | StaticDamageCondition::CombatOnly => true,
            StaticDamageCondition::SourceAttacking => self
                .active_flow()
                .combat
                .as_ref()
                .is_some_and(|combat| {
                    combat
                        .attackers
                        .iter()
                        .any(|assignment| assignment.attacker == source)
                }),
            StaticDamageCondition::SourceUntapped
            | StaticDamageCondition::SourceUntappedCombat => self
                .object(source)
                .is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.tapped)
                }),
            StaticDamageCondition::AttachedObjectNotEnchantment => {
                let Some(attached) = self.attached_object(source) else {
                    return Ok(false);
                };
                let enchantment = self
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for("Enchantment")
                    .ok_or(EngineFault::Characteristics)?;
                let characteristics = self
                    .current_characteristics(attached)
                    .map_err(|_| EngineFault::Characteristics)?;
                !characteristics.type_line.card_types.contains(&enchantment)
            }
        })
    }

    fn static_damage_affected(
        &self,
        damage: &DamageEvent,
        restriction_source: ObjectId,
        source: &StaticDamageSource,
        recipient: StaticDamageRecipient,
        condition: StaticDamageCondition,
        outcome: StaticDamageOutcome,
    ) -> Result<Option<DamageAffected>, EngineFault> {
        if matches!(
            outcome,
            StaticDamageOutcome::RedirectToAttachedObject
                | StaticDamageOutcome::RedirectToAttachedObjectController
        ) && self.attached_object(restriction_source).is_none()
        {
            return Ok(None);
        }
        let (objects, player) = self.static_damage_recipients(restriction_source, recipient)?;
        for assignment in &damage.assignments {
            if condition.combat_only() && !assignment.combat {
                continue;
            }
            if !self.static_damage_source_matches(&assignment.source, source, restriction_source)? {
                continue;
            }
            for damage_recipient in &assignment.recipients {
                if recipient_amount(damage_recipient) <= CheckedI64::ZERO
                    || !self.static_damage_recipient_matches(
                        &assignment.source,
                        recipient,
                        damage_recipient,
                        &objects,
                        player,
                    )
                {
                    continue;
                }
                return Ok(Some(match damage_recipient {
                    DamageRecipient::Player { player, .. } => DamageAffected::Player(*player),
                    DamageRecipient::Object { object, .. } => DamageAffected::Object(*object),
                }));
            }
        }
        Ok(None)
    }

    fn static_damage_recipients(
        &self,
        source: ObjectId,
        recipient: StaticDamageRecipient,
    ) -> Result<(BTreeSet<ObjectId>, Option<PlayerId>), EngineFault> {
        match recipient {
            StaticDamageRecipient::Source => Ok((BTreeSet::from([source]), None)),
            StaticDamageRecipient::AttachedObject
            | StaticDamageRecipient::AttachedObjectAndSource => {
                Ok((self.attached_object(source).into_iter().collect(), None))
            }
            StaticDamageRecipient::SourceAndCreaturesBandedWithSource => {
                let combat = self
                    .active_flow()
                    .combat
                    .as_ref()
                    .ok_or(EngineFault::ProgramEvaluation)?;
                Ok((
                    super::combat::band_members(combat, source)
                        .into_iter()
                        .collect(),
                    None,
                ))
            }
            StaticDamageRecipient::ControllerCreatures => {
                let controller = self
                    .controller(source)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                let mut creatures = BTreeSet::new();
                if let Some(creature_type) = self.pack.creature_type() {
                    for object in self
                        .rules_objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
                    {
                        let current = self
                            .current_characteristics_shared(object)
                            .map_err(|_| EngineFault::Characteristics)?;
                        if current.controller == Some(controller)
                            && current.type_line.card_types.contains(&creature_type)
                        {
                            creatures.insert(object);
                        }
                    }
                }
                Ok((creatures, None))
            }
            StaticDamageRecipient::ControllerAndOtherPermanents => {
                self.controller_and_other_permanents(source)
            }
            StaticDamageRecipient::Controller => Ok((
                BTreeSet::new(),
                Some(
                    self.controller(source)
                        .ok_or(EngineFault::ProgramEvaluation)?,
                ),
            )),
            StaticDamageRecipient::All => Ok((BTreeSet::new(), None)),
        }
    }

    fn static_damage_recipient_matches(
        &self,
        assignment_source: &ObjectReference,
        recipient_kind: StaticDamageRecipient,
        damage_recipient: &DamageRecipient,
        objects: &BTreeSet<ObjectId>,
        player: Option<PlayerId>,
    ) -> bool {
        let source_is_attached = recipient_kind == StaticDamageRecipient::AttachedObjectAndSource
            && objects
                .iter()
                .any(|object| self.object_reference_matches(assignment_source, *object));
        static_damage_recipient_matches(
            damage_recipient,
            objects,
            player,
            recipient_kind == StaticDamageRecipient::All || source_is_attached,
        )
    }

    fn apply_static_damage_interception(
        &self,
        damage: &mut DamageEvent,
        source: ObjectId,
        program: ProgramId,
    ) -> Result<(), EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let restriction = restrictions
            .iter()
            .find(|restriction| restriction.source == source && restriction.program == program)
            .map(|restriction| &restriction.restriction)
            .ok_or(EngineFault::ProgramEvaluation)?;
        if *restriction == StaticRestriction::RedirectUnblockedCombatDamageToSource {
            let redirection = self
                .standing_unblocked_redirection(source)
                .ok_or(EngineFault::ProgramEvaluation)?;
            return self.redirect_unblocked_damage(damage, redirection);
        }
        let StaticRestriction::DamageInterception {
            source: damage_source,
            recipient: recipient_kind,
            condition,
            outcome,
        } = restriction.clone()
        else {
            return Err(EngineFault::ProgramEvaluation);
        };
        if !self.static_damage_condition_active(source, condition)? {
            return Err(EngineFault::ProgramEvaluation);
        }
        let (objects, player) = self.static_damage_recipients(source, recipient_kind)?;
        match outcome {
            StaticDamageOutcome::Prevent => {
                for assignment in &mut damage.assignments {
                    if condition.combat_only() && !assignment.combat
                        || super::damage_prevention_prohibition::holds_for(
                            self,
                            &assignment.source,
                            assignment.combat,
                        )
                    {
                        continue;
                    }
                    if !self.static_damage_source_matches(
                        &assignment.source,
                        &damage_source,
                        source,
                    )? {
                        continue;
                    }
                    for recipient in &mut assignment.recipients {
                        if self.static_damage_recipient_matches(
                            &assignment.source,
                            recipient_kind,
                            recipient,
                            &objects,
                            player,
                        ) {
                            set_recipient_amount(recipient, CheckedI64::ZERO);
                        }
                    }
                    assignment
                        .recipients
                        .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
                }
            }
            StaticDamageOutcome::RedirectToSource => {
                player.ok_or(EngineFault::ProgramEvaluation)?;
                for assignment in &mut damage.assignments {
                    if condition.combat_only() && !assignment.combat
                        || !self.static_damage_source_matches(
                            &assignment.source,
                            &damage_source,
                            source,
                        )?
                    {
                        continue;
                    }
                    for recipient in &mut assignment.recipients {
                        if self.static_damage_recipient_matches(
                            &assignment.source,
                            recipient_kind,
                            recipient,
                            &objects,
                            player,
                        ) {
                            let amount = recipient_amount(recipient);
                            *recipient = DamageRecipient::Object {
                                object: source,
                                amount,
                            };
                        }
                    }
                }
            }
            StaticDamageOutcome::RedirectToAttachedObjectController => {
                let Some(attached) = self.attached_object(source) else {
                    return Ok(());
                };
                let controller = self
                    .controller(attached)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                let game = self.address().game;
                for assignment in &mut damage.assignments {
                    if !self.static_damage_source_matches(
                        &assignment.source,
                        &damage_source,
                        source,
                    )? {
                        continue;
                    }
                    for recipient in &mut assignment.recipients {
                        if recipient_amount(recipient) > CheckedI64::ZERO
                            && self.static_damage_recipient_matches(
                                &assignment.source,
                                recipient_kind,
                                recipient,
                                &objects,
                                player,
                            )
                        {
                            let amount = recipient_amount(recipient);
                            *recipient = DamageRecipient::Player {
                                game,
                                player: controller,
                                amount,
                            };
                        }
                    }
                }
            }
            StaticDamageOutcome::RedirectToSourceController => {
                let protected = player.ok_or(EngineFault::ProgramEvaluation)?;
                self.redirect_to_source_controller(damage, source, &damage_source, protected)?;
            }
            StaticDamageOutcome::RedirectToAttachedObject => {
                let player = player.ok_or(EngineFault::ProgramEvaluation)?;
                let Some(attached) = self.attached_object(source) else {
                    return Ok(());
                };
                for assignment in &mut damage.assignments {
                    if !self.static_damage_source_matches(
                        &assignment.source,
                        &damage_source,
                        source,
                    )? {
                        continue;
                    }
                    for recipient in &mut assignment.recipients {
                        if matches!(recipient, DamageRecipient::Player { player: target, amount, .. }
                            if *target == player && *amount > CheckedI64::ZERO)
                        {
                            let amount = recipient_amount(recipient);
                            *recipient = DamageRecipient::Object {
                                object: attached,
                                amount,
                            };
                        }
                    }
                }
            }
            // A colorless-source override decodes from its own restriction
            // kind, so it never reaches an applied interception.
            StaticDamageOutcome::ColorlessSourceForColors { .. }
            | StaticDamageOutcome::ControllerLifeFloor { .. }
            | StaticDamageOutcome::AsInfect => {
                return Err(EngineFault::ProgramEvaluation);
            }
        }
        Ok(())
    }

    /// The damage of each matching source to `protected` is dealt to the
    /// controller of that source instead (rule 614.9).
    fn redirect_to_source_controller(
        &self,
        damage: &mut DamageEvent,
        restriction_source: ObjectId,
        expected: &StaticDamageSource,
        protected: PlayerId,
    ) -> Result<(), EngineFault> {
        for assignment in &mut damage.assignments {
            if !self.static_damage_source_matches(
                &assignment.source,
                expected,
                restriction_source,
            )? {
                continue;
            }
            let controller = self
                .damage_source_characteristics(&assignment.source)?
                .controller
                .ok_or(EngineFault::ProgramEvaluation)?;
            for recipient in &mut assignment.recipients {
                if let DamageRecipient::Player { player, amount, .. } = recipient
                    && *player == protected
                    && *amount > CheckedI64::ZERO
                {
                    *player = controller;
                }
            }
        }
        Ok(())
    }

    fn apply_persisted_redirection(
        &self,
        damage: &mut DamageEvent,
        before: EffectState,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        let EffectKind::Replacement(replacement) = &before.kind else {
            return Err(EngineFault::ProgramEvaluation);
        };
        if replacement.predicate
            == Some(crate::state::ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if replacement.predicate == Some(DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE) {
            return self.apply_damage_redirection_to_player(damage, before, mutations);
        }
        if replacement.predicate == Some(CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE) {
            return self.apply_chosen_source_damage_reflection(damage, before, mutations);
        }
        if replacement.predicate
            == Some(crate::state::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE)
        {
            let redirection = self
                .created_unblocked_redirection(&before)
                .ok_or(EngineFault::ProgramEvaluation)?;
            return self.redirect_unblocked_damage(damage, redirection);
        }
        if matches!(
            replacement.predicate,
            Some(
                CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
                    | TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
            )
        ) {
            return damage_redirection::apply(self, damage, before, mutations);
        }
        if replacement.predicate != Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE) {
            return Err(EngineFault::ProgramEvaluation);
        }
        let [
            TypedValue::Player(player),
            TypedValue::Object(source),
            TypedValue::Object(ObjectReference::Live(target)),
        ] = before.captured.as_slice()
        else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let mut redirected = false;
        for assignment in &mut damage.assignments {
            if &assignment.source != source {
                continue;
            }
            for recipient in &mut assignment.recipients {
                let DamageRecipient::Object { object, amount } = *recipient else {
                    continue;
                };
                if object == *target && amount > CheckedI64::ZERO {
                    *recipient = DamageRecipient::Player {
                        game: self.address().game,
                        player: *player,
                        amount,
                    };
                    redirected = true;
                }
            }
        }
        if !redirected {
            return Err(EngineFault::ProgramEvaluation);
        }
        mutations.push(MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before),
        });
        Ok(())
    }

    fn apply_chosen_source_damage_reflection(
        &self,
        damage: &mut DamageEvent,
        before: EffectState,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        let [
            TypedValue::Player(player),
            TypedValue::Object(chosen_source),
        ] = before.captured.as_slice()
        else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let RulesSource::Object(reflection_source) = &before.source else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let reflected_player = super::trigger_reference::reference_controller(self, chosen_source)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let reflected =
            damage
                .assignments
                .iter()
                .try_fold(CheckedI64::ZERO, |total, assignment| {
                    if &assignment.source != chosen_source {
                        return Ok(total);
                    }
                    assignment
                        .recipients
                        .iter()
                        .try_fold(total, |total, recipient| {
                            let amount = match recipient {
                                DamageRecipient::Player {
                                    player: recipient,
                                    amount,
                                    ..
                                } if recipient == player => *amount,
                                DamageRecipient::Player { .. } | DamageRecipient::Object { .. } => {
                                    CheckedI64::ZERO
                                }
                            };
                            total
                                .checked_add(amount)
                                .map_err(|_| EngineFault::ProgramEvaluation)
                        })
                })?;
        if reflected <= CheckedI64::ZERO {
            return Err(EngineFault::ProgramEvaluation);
        }
        damage.assignments.push(DamageSourceAssignment {
            source: reflection_source.clone(),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: self.address().game,
                player: reflected_player,
                amount: reflected,
            }],
            exceptions: crate::state::DamageExceptions::default(),
        });
        mutations.push(MagicEventKind::EffectRemoved {
            effect: before.id,
            before: Box::new(before),
        });
        Ok(())
    }

    fn apply_damage_redirection_to_player(
        &self,
        damage: &mut DamageEvent,
        before: EffectState,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        let EffectKind::Replacement(replacement) = &before.kind else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let [
            TypedValue::Player(player),
            TypedValue::Object(ObjectReference::Live(target)),
        ] = before.captured.as_slice()
        else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let mut remaining = replacement
            .remaining
            .filter(|amount| *amount > CheckedI64::ZERO)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let before_remaining = remaining;
        for assignment in &mut damage.assignments {
            let mut redirected = CheckedI64::ZERO;
            for recipient in &mut assignment.recipients {
                let DamageRecipient::Object { object, amount } = recipient else {
                    continue;
                };
                if *object != *target
                    || *amount <= CheckedI64::ZERO
                    || remaining == CheckedI64::ZERO
                {
                    continue;
                }
                let applied = (*amount).min(remaining);
                *amount = amount
                    .checked_sub(applied)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                remaining = remaining
                    .checked_sub(applied)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                redirected = redirected
                    .checked_add(applied)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
            assignment
                .recipients
                .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
            if redirected > CheckedI64::ZERO {
                assignment.recipients.push(DamageRecipient::Player {
                    game: self.address().game,
                    player: *player,
                    amount: redirected,
                });
            }
        }
        if remaining == before_remaining {
            return Err(EngineFault::ProgramEvaluation);
        }
        if remaining == CheckedI64::ZERO {
            mutations.push(MagicEventKind::EffectRemoved {
                effect: before.id,
                before: Box::new(before),
            });
        } else {
            let mut after = before.clone();
            let EffectKind::Replacement(after_replacement) = &mut after.kind else {
                unreachable!("cloned replacement effect")
            };
            after_replacement.remaining = Some(remaining);
            mutations.push(MagicEventKind::EffectChanged {
                effect: before.id,
                before: Box::new(before),
                after: Box::new(after),
            });
        }
        Ok(())
    }
}

include!("prevention_recipient_match.rs");

#[path = "prevention_counter_backed.rs"]
mod counter_backed;

type CounterChanges = BTreeMap<(ObjectId, crate::state::CounterKindId), (CheckedI64, CheckedI64)>;

#[path = "prevention_matching.rs"]
mod matching;
#[path = "prevention_receipts.rs"]
mod receipts;
#[cfg(test)]
pub(in crate::game) use matching::assert_source_combat_prevention_matches_source_not_recipient;
#[allow(
    clippy::wildcard_imports,
    reason = "this private prevention shard supplies local helpers only"
)]
use matching::*;
