use std::collections::BTreeMap;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::evaluator::RuntimeValue;
use super::in_flight::InFlightSubject;
use super::payment_requirement::{requirement_amount, scale_requirement, target_count};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, ManaPaymentChoice, PendingManaPaymentDecision,
};
use crate::state::{
    MagicEventKind, ManaRequirement, ManaUnit, ObjectReference, StackChoices, ZoneChangeRequest,
};
#[path = "payment_assist.rs"]
pub(super) mod assist;
#[path = "payment_availability.rs"]
mod availability;
pub use assist::{AssistContribution, AssistManaStage, AssistManaWindows, AssistProgress};
#[path = "payment_convoke.rs"]
pub(super) mod convoke;
#[path = "payment_counter_mana.rs"]
mod counter_mana;
#[path = "payment_delve.rs"]
pub(super) mod delve;
#[path = "payment_improvise.rs"]
pub(super) mod improvise;
#[path = "payment_spell_assistance.rs"]
pub(super) mod spell_assistance;
#[path = "payment_waterbend.rs"]
pub(super) mod waterbend;

#[path = "payment_mana_production.rs"]
pub(super) mod mana_production;
#[path = "payment_nested_sacrifice.rs"]
pub(super) mod nested_sacrifice;
#[path = "payment_phyrexian_cast.rs"]
mod phyrexian_cast;
#[path = "payment_prospective_source.rs"]
mod prospective_source;
pub(in crate::game) use prospective_source::{
    is_prospective_counted_source, prospective_counted_sources,
};
#[path = "payment_resolution_mana.rs"]
pub(super) mod resolution_mana;
#[path = "payment_source_history.rs"]
mod source_history;
#[path = "payment_source_offsets.rs"]
mod source_offsets;
#[path = "payment_sources.rs"]
pub(super) mod sources;
pub(in crate::game) use mana_production::{ManaProductionQuery, qualification};
include!("payment_apply_choice.rs");
#[derive(Clone, Default)]
pub(super) struct ManaSourcePaymentPlan {
    pub mutations: Vec<MagicEventKind>,
    pub zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub mana_activations: Vec<super::command::ManaActivationObservation>,
    pub delve: Vec<ObjectId>,
    /// Random discards that pay a resolution cost list.
    pub(super) random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    pub(super) forecast_source: Option<crate::state::LastKnownId>,
    pub(super) ordered_source_ends: Vec<(usize, usize)>,
    pub(super) ordered_departures: BTreeMap<ObjectId, crate::state::LastKnownId>,
}

#[path = "payment_ordered_commit.rs"]
mod ordered_commit;

#[derive(Clone, Copy)]
enum PlanGoal {
    Find,
    Check,
}

/// The sources a payment plan starts from: those already activated, the
/// special sources already used, and those it must leave untouched.
#[derive(Default, Clone, Copy)]
struct PlanSources<'a> {
    selected: &'a [ManaAbilityActivation],
    special_sources: &'a [crate::state::EffectId],
    protected_sources: &'a [ObjectId],
    reserved_tap: Option<ObjectId>,
}
impl MagicEngine {
    pub(super) fn suspend_for_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: &StackChoices,
    ) -> MagicOutcome {
        self.suspend_subject_for_payment(
            meta,
            super::in_flight::InFlightSubject::Cast(object),
            choices,
        )
    }
    pub(super) fn suspend_subject_for_payment(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> MagicOutcome {
        let timing_choices = super::paid_flash::timing_choices(self, subject, choices);
        let choices = timing_choices.as_ref();
        if let Some(outcome) = super::cost_recipient::ask(self, meta, subject, choices) {
            return outcome;
        }
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && self
                .in_flight
                .as_ref()
                .is_some_and(|cursor| cursor.mana_ability.is_none())
            && self.mana_color_is_missing(meta.player, activation, choices)
        {
            return rejected(CommandRejection::IllegalManaAbilityDecision);
        }
        let mut in_flight = if let Some(value) = self.in_flight.take() {
            // Target resumption validates the complete fence before it can
            // transition into payment, so only the handoff identity remains.
            // An opponent may have made the last choice, the targets they
            // choose for the ability's controller, and the payment then
            // passes back to the controller.
            let handed_back = !matches!(value.stage, super::in_flight::InFlightStage::Payment(_));
            if !value.matches_resume_meta(meta)
                || (value.decision_player != meta.player && !handed_back)
                || value.subject != subject
            {
                self.in_flight = Some(value);
                return rejected(CommandRejection::InvalidInFlightCast);
            }
            value
        } else {
            let created = match subject {
                super::in_flight::InFlightSubject::Cast(object) => {
                    super::in_flight::InFlightAction::for_payment_cast(
                        &self.state,
                        meta,
                        object,
                        choices.clone(),
                    )
                }
                super::in_flight::InFlightSubject::CastBack(_) => {
                    super::in_flight::InFlightAction::for_payment_cast_subject(
                        &self.state,
                        meta,
                        subject,
                        choices.clone(),
                    )
                }
                super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                    super::in_flight::InFlightAction::for_payment_activation(
                        &self.state,
                        meta,
                        activation,
                        choices.clone(),
                    )
                }
                super::in_flight::InFlightSubject::SpecialAction(effect) => {
                    super::in_flight::InFlightAction::for_payment_special_action(
                        &self.state,
                        meta,
                        effect,
                        choices.clone(),
                    )
                }
                _ => return faulted(EngineFault::InvalidInFlightSource),
            };
            match created {
                Ok(value) => value,
                Err(code) => return faulted(code),
            }
        };
        let payer = if let super::in_flight::InFlightSubject::Cast(object) = subject {
            super::cast_method::controller(self, object, meta.player)
        } else {
            meta.player
        };
        if !matches!(in_flight.stage, super::in_flight::InFlightStage::Payment(_))
            && let Err(code) = in_flight.begin_payment_for_player(payer, choices.clone())
        {
            self.in_flight = Some(in_flight);
            return faulted(code);
        }
        self.in_flight = Some(in_flight);
        self.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }

    pub(super) fn suspend_resolution_for_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
    ) -> MagicOutcome {
        self.suspend_resolution_for_payment_with_choices(
            meta,
            object,
            decision_player,
            StackChoices::default(),
        )
    }

    pub(super) fn suspend_post_boundary_resolution_for_payment(
        &mut self,
        mut meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
        choices: StackChoices,
    ) -> MagicOutcome {
        meta.base_revision = self.state.revision;
        self.suspend_resolution_for_payment_with_choices(meta, object, decision_player, choices)
    }

    fn suspend_resolution_for_payment_with_choices(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
        choices: StackChoices,
    ) -> MagicOutcome {
        if self.in_flight.is_some() {
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let in_flight = match super::in_flight::InFlightAction::for_resolution_payment(
            &self.state,
            meta,
            object,
            decision_player,
            choices,
        ) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        self.in_flight = Some(in_flight);
        self.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }

    pub(super) fn resume_payment(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let MagicCommand::ChoosePayment {
            decision_id,
            decision_revision,
            choice,
        } = command.clone()
        else {
            return faulted(EngineFault::DecisionRouting);
        };
        let (key, _) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || !matches!(in_flight.stage, super::in_flight::InFlightStage::Payment(_))
            || in_flight.validate_fence_in(self).is_err()
        {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let outcome = self.apply_payment_choice(meta, choice);
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    pub(super) fn finish_paid_subject(
        &mut self,
        meta: MagicCommandMeta,
        decision_player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        if super::resolution_evaluation::mana_payment::current(self).is_some() {
            return super::resolution_evaluation::mana_payment::finish(
                self,
                meta,
                subject.object(),
                Some(sources),
            );
        }
        match subject {
            super::in_flight::InFlightSubject::Cast(object)
            | super::in_flight::InFlightSubject::CastBack(object) => {
                self.finish_cast_with_sources(meta, object, choices, sources)
            }
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                if super::morph::is_cast_subject(self, activation)
                    && self
                        .in_flight
                        .as_ref()
                        .is_some_and(|cursor| cursor.mana_ability.is_none())
                {
                    return super::morph::finish_paid_cast(self, meta, activation, sources);
                }
                match self
                    .in_flight
                    .as_ref()
                    .and_then(|value| value.mana_ability.as_deref().cloned())
                {
                    Some(mana_ability) => {
                        self.finish_mana_ability_payment(meta, &mana_ability, choices, sources)
                    }
                    None => self.finish_activation_with_sources(
                        meta, activation, choices, sources, None, false,
                    ),
                }
            }
            super::in_flight::InFlightSubject::CombatDeclaration => {
                super::combat_declaration_payment::finish_paid(self, meta, sources)
            }
            super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                if super::counter_unless_paid::is_active_resolution_ability(self, object) {
                    super::counter_unless_paid::finish_paid_resolution_ability(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                } else if super::combat_target_payment::is_active(self, object) {
                    super::combat_target_payment::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                } else {
                    super::triggers::destroy_unless_paid::finish_paid_resolution_ability(
                        self,
                        meta,
                        decision_player,
                        object,
                        choices,
                        sources,
                    )
                }
            }
            super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                if super::repeated_graveyard_choice::current_payment_choices(self, object).is_some()
                {
                    super::repeated_graveyard_choice::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        choices,
                        sources,
                    )
                } else if super::destruction_life_payment::is_active(self, object) {
                    super::destruction_life_payment::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                } else if super::destruction_payment::is_active(self, object) {
                    super::destruction_payment::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                } else if super::combat_target_payment::is_active(self, object) {
                    super::combat_target_payment::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                } else if super::resolution_staged_spell::requirements(self.rules_query(), object)
                    .is_some()
                {
                    super::resolution_staged_spell::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        choices,
                        sources,
                    )
                } else {
                    super::counter_unless_paid::finish_paid(
                        self,
                        meta,
                        decision_player,
                        object,
                        sources,
                    )
                }
            }
            super::in_flight::InFlightSubject::PlayLand(_)
            | super::in_flight::InFlightSubject::TurnUntap(_) => {
                faulted(EngineFault::InvalidInFlightSource)
            }
            super::in_flight::InFlightSubject::SpecialAction(effect) => {
                self.finish_effect_payment_special_action_with_sources(meta, effect, sources)
            }
            _ => faulted(EngineFault::InvalidInFlightSource),
        }
    }

    fn finish_declined_resolution_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        if let Some(outcome) =
            super::triggers::destroy_unless_paid::finish_declined_if_active(self, meta, object)
        {
            return outcome;
        }
        if super::triggers::each_player_damage_payment::is_active(self, object) {
            return self.finish_declined_each_player_damage_payment(meta, object);
        }
        let in_flight = self.in_flight.take();
        if in_flight.as_ref().is_none_or(|value| {
            !value.matches_resume_meta(meta)
                || value.subject != super::in_flight::InFlightSubject::ResolutionAbility(object)
        }) {
            self.in_flight = in_flight;
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        self.in_flight = in_flight.clone();
        let outcome = self.resolve_stack_ability_payment_outcome(
            meta,
            object,
            vizier_content_magic::ResolutionPaymentOutcome::Declined,
            StackChoices::default(),
            ManaSourcePaymentPlan::default(),
            None,
        );
        if !outcome.accepted_payment_boundary() {
            self.in_flight = in_flight;
        }
        outcome
    }
}

fn pays_life_on_resolution(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> bool {
    super::counter_unless_paid::pays_life_on_resolution(engine, subject)
        || super::destruction_life_payment::pays_life_on_resolution(engine, subject)
}

impl MagicEngine {
    pub(super) fn auto_source_plan(
        &self,
        player: PlayerId,
        object: ObjectId,
        requirements: &[ManaRequirement],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_source_plan_with_selected(player, object, requirements, &[])
    }

    pub(super) fn auto_source_plan_with_selected(
        &self,
        player: PlayerId,
        object: ObjectId,
        requirements: &[ManaRequirement],
        selected: &[ManaAbilityActivation],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_pay_plan_with_selected(player, object, requirements, selected)
    }

    pub(super) fn auto_pay_plan_with_selected(
        &self,
        player: PlayerId,
        object: ObjectId,
        requirements: &[ManaRequirement],
        selected: &[ManaAbilityActivation],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_pay_plan_for_subject_with_selected(
            player,
            super::in_flight::InFlightSubject::Cast(object),
            requirements,
            selected,
        )
    }

    pub(super) fn auto_pay_plan_for_subject_with_selected(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
        selected: &[ManaAbilityActivation],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_pay_plan_for_subject_with_payment_selected(
            player,
            subject,
            requirements,
            selected,
            &[],
        )
    }

    pub(super) fn auto_pay_plan_for_subject_with_payment_selected(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
        selected: &[ManaAbilityActivation],
        special_sources: &[crate::state::EffectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
            player,
            subject,
            requirements,
            selected,
            special_sources,
            &[],
        )
    }

    pub(super) fn auto_pay_plan_for_subject_with_payment_selected_and_protected(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
        selected: &[ManaAbilityActivation],
        special_sources: &[crate::state::EffectId],
        protected_sources: &[ObjectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.payment_plan(
            player,
            subject,
            requirements,
            PlanSources {
                selected,
                special_sources,
                protected_sources,
                reserved_tap: None,
            },
            PlanGoal::Find,
        )
    }

    /// Whether some plan pays `requirements` for the subject from untouched
    /// sources: the question the payable range of `X` asks many times over.
    pub(super) fn subject_has_plan(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
    ) -> bool {
        self.payment_plan(
            player,
            subject,
            requirements,
            PlanSources::default(),
            PlanGoal::Check,
        )
        .is_some()
            || nested_sacrifice::can_pay(self, player, subject, requirements, None)
    }

    /// A check may return an empty witness. Only Find needs the actual sources.
    fn payment_plan(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
        sources: PlanSources<'_>,
        goal: PlanGoal,
    ) -> Option<Vec<ManaAbilityActivation>> {
        let PlanSources {
            selected,
            special_sources,
            protected_sources,
            reserved_tap,
        } = sources;
        let base_pool = self.mana_after_payment_activations_for_subject(
            player,
            subject,
            selected,
            special_sources,
        )?;
        let spend_kind = self.mana_spend_kind_for_subject(subject);
        let unlimited_mana = self.unlimited_mana_for(player);
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        let required_taps = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.subject == subject)
            .and_then(|cursor| match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices) => {
                    super::additional_cost::untap::pending_taps(self, subject, choices)
                }
                _ => None,
            })
            .unwrap_or_default();
        // The existing pool is the unique zero-additional-source plan.
        // Check it before enumerating or costing battlefield activations.
        // An untap cost can still require an activation on a specific source.
        if required_taps.is_empty()
            && let Some(payment) = super::mana::spend_mana(
                &base_pool,
                requirements,
                &spend_kind,
                &permissions,
                unlimited_mana,
            )
        {
            return Some(match goal {
                PlanGoal::Find => {
                    super::payment_search::completed_sources(selected.to_vec(), &payment.record)
                }
                PlanGoal::Check => Vec::new(),
            });
        }
        let available = self
            .payment_mana_candidates(player, subject, false)
            .into_iter()
            .filter(|activation| {
                self.mana_source_compatible_with_sequence(*activation, selected)
                    && self.mana_source_compatible_with_additional_cost(*activation)
                    && (reserved_tap != Some(activation.source)
                        || self.mana_source_compatible_with_cost_tap(*activation))
            })
            .collect::<Vec<_>>();
        let activation_permissions = self.mana_spend_permissions(player);
        let static_cost_sources = self.static_cost_source_candidates();
        let ranks = super::payment_rank::SourceRanks::new(player, protected_sources);
        let request = super::payment_search::PlanRequest {
            ranks: &ranks,
            engine: self,
            player,
            subject,
            available: &available,
            requirements,
            spend_kind,
            unlimited_mana,
            permissions: &permissions,
            activation_permissions: &activation_permissions,
            selected,
            base_pool: &base_pool,
            static_cost_sources: &static_cost_sources,
            required_taps: &required_taps,
        };
        match goal {
            PlanGoal::Find => super::payment_search::find_plan(&request),
            PlanGoal::Check => super::payment_search::plan_exists(&request).then(Vec::new),
        }
    }

    pub(super) fn can_pay_with_special_sources(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
    ) -> bool {
        if super::controlled_play::is_instructed_cast(self, subject) {
            return false;
        }
        let Some(effect) = super::life_paid_mana::payment_sources(self, player, &[])
            .first()
            .copied()
        else {
            return false;
        };
        let maximum = requirements
            .iter()
            .copied()
            .try_fold(0_usize, |total, requirement| {
                usize::try_from(requirement_amount(requirement).get())
                    .ok()
                    .and_then(|amount| total.checked_add(amount))
            })
            .unwrap_or(0);
        let mut selected = Vec::new();
        for _ in 1..=maximum {
            if !super::life_paid_mana::payment_sources(self, player, &selected).contains(&effect) {
                break;
            }
            selected.push(effect);
            if self
                .mana_after_payment_activations_for_subject(player, subject, &[], &selected)
                .and_then(|mana| {
                    let permissions = self.mana_spend_permissions_for_subject(player, subject);
                    let unlimited = self.unlimited_mana_for(player);
                    super::mana::spend_mana(
                        &mana,
                        requirements,
                        &self.mana_spend_kind_for_subject(subject),
                        &permissions,
                        unlimited,
                    )
                })
                .is_some()
            {
                return true;
            }
            if self
                .auto_pay_plan_for_subject_with_payment_selected(
                    player,
                    subject,
                    requirements,
                    &[],
                    &selected,
                )
                .is_some()
            {
                return true;
            }
        }
        false
    }

    pub(super) fn available_mana_abilities(&self, player: PlayerId) -> Vec<ManaAbilityActivation> {
        self.mana_abilities_with_funding(player, false).activations
    }

    pub(super) fn available_priority_mana_abilities(
        &self,
        player: PlayerId,
    ) -> Vec<ManaAbilityActivation> {
        self.mana_abilities_with_funding(player, true).activations
    }

    fn mana_abilities_with_funding(
        &self,
        player: PlayerId,
        may_open_payment: bool,
    ) -> super::effective_mana::ManaOffers {
        let _span = crate::state::profile::span("mana_available");
        let player_state = self.player(player);
        let permissions = {
            let _span = crate::state::profile::span("mana_permissions");
            self.mana_spend_permissions(player)
        };
        let static_cost_sources = {
            let _span = crate::state::profile::span("mana_static_cost_sources");
            self.static_cost_source_candidates()
        };
        // Each color choice has the same activation cost and funding sources.
        let mut payment_plans = BTreeMap::new();
        let mut offers = self.memoized_structural_mana_abilities(player, false, true);
        offers.activations = offers
            .activations
            .into_iter()
            // Variable activations at priority use the ordinary announcement.
            // Payment sources bind the variable as part of their selection.
            .filter(|activation| self.mana_counter_payment_limit(*activation).is_none())
            .filter(|activation| {
                let Some(player_state) = player_state else {
                    return false;
                };
                let requirements = {
                    let _span = crate::state::profile::span("mana_requirements");
                    self.mana_activation_requirements_with_static_cost_sources(
                        *activation,
                        &static_cost_sources,
                    )
                };
                let Some(requirements) = requirements else {
                    return false;
                };
                let _span = crate::state::profile::span("mana_spend");
                requirements.is_empty()
                    || super::mana::spend_mana(
                        &player_state.mana,
                        &requirements,
                        &self.mana_spend_kind_for_activation_source(activation.source),
                        &permissions,
                        self.unlimited_mana_for(player),
                    )
                    .is_some()
                    || may_open_payment
                        && *payment_plans
                            .entry((activation.source, activation.ability_ordinal))
                            .or_insert_with(|| {
                                let subject =
                                    InFlightSubject::ActivatedAbility(super::AbilityActivation {
                                        source: activation.source,
                                        ability_ordinal: activation.ability_ordinal,
                                    });
                                self.subject_has_plan(player, subject, &requirements)
                                    || self.can_pay_with_special_sources(
                                        player,
                                        subject,
                                        &requirements,
                                    )
                            })
            })
            .collect();
        offers
    }

    pub(super) fn mana_activation_requirements(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<Vec<ManaRequirement>> {
        let static_cost_sources = self.static_cost_source_candidates();
        self.mana_activation_requirements_with_static_cost_sources(activation, &static_cost_sources)
    }

    pub(super) fn mana_activation_requirements_with_static_cost_sources(
        &self,
        activation: ManaAbilityActivation,
        static_cost_sources: &[ObjectId],
    ) -> Option<Vec<ManaRequirement>> {
        if convoke::is_tapping(activation) || delve::is_delve(activation) {
            return Some(Vec::new());
        }
        let ability =
            self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)?;
        let mut requirements = if ability.activation.as_ref().is_some_and(|activation| {
            activation.mana_cost.is_some() || activation.dynamic_mana_cost.is_some()
        }) {
            self.locked_activation_mana_cost_for_source(
                activation.source,
                ability,
                &BTreeMap::new(),
            )?
        } else {
            Vec::new()
        };
        // A mana activation is neither a spell with its own reduction
        // nor a commander cast. Only battlefield modifiers and the ability's
        // own text can change its cost.
        let adjusts_itself = ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.cost_adjustment.is_some());
        if !adjusts_itself && static_cost_sources.is_empty() && !crate::state::verifying_memos() {
            return Some(requirements);
        }
        self.apply_static_cost_modifiers_from_sources(
            super::in_flight::InFlightSubject::ActivatedAbility(super::AbilityActivation {
                source: activation.source,
                ability_ordinal: activation.ability_ordinal,
            }),
            &StackChoices::default(),
            &mut requirements,
            static_cost_sources,
            None,
        )?;
        Some(requirements)
    }

    pub(super) fn mana_after_activations_for_subject(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        sources: &[ManaAbilityActivation],
    ) -> Option<Vec<ManaUnit>> {
        if sources.is_empty() {
            return Some(self.player(player)?.mana.clone());
        }
        let key = super::payment_memo::key_for(self, player, subject, sources);
        if let super::payment_memo::Remembered::Known(pool) =
            super::payment_memo::pool(&self.state, player, key)
        {
            if crate::state::verifying_memos() {
                let fresh =
                    self.mana_after_activations_for_subject_uncached(player, subject, sources);
                crate::state::check_memo("mana pool", &pool, &fresh);
            }
            return pool;
        }
        let pool = self.mana_after_activations_for_subject_uncached(player, subject, sources);
        super::payment_memo::remember_pool(&self.state, player, key, pool.as_deref());
        pool
    }

    fn mana_after_activations_for_subject_uncached(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        sources: &[ManaAbilityActivation],
    ) -> Option<Vec<ManaUnit>> {
        let player_state = self.player(player)?;
        let mut mana = player_state.mana.clone();
        let available = self.payment_mana_candidates(
            player,
            subject,
            sources
                .iter()
                .any(|activation| activation.sacrifice.is_some()),
        );
        let rewards = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.subject == subject && cursor.decision_player == player)
            .map(|cursor| &cursor.source_mana_rewards);
        sources::preview(
            self,
            player,
            &available,
            sources,
            rewards,
            &mut mana,
            delve::applies(self, player, subject),
        )
        .ok()?;
        Some(mana)
    }

    pub(super) fn mana_after_payment_activations_for_subject(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        sources: &[ManaAbilityActivation],
        special_sources: &[crate::state::EffectId],
    ) -> Option<Vec<ManaUnit>> {
        let mut mana = self.mana_after_activations_for_subject(player, subject, sources)?;
        super::life_paid_mana::extend_payment_sources(
            self,
            player,
            special_sources,
            &mut mana,
            &mut Vec::new(),
        )
        .ok()?;
        Some(mana)
    }

    pub(super) fn payable_mana_abilities_for_subject(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        selected: &[ManaAbilityActivation],
    ) -> Vec<ManaAbilityActivation> {
        let mut payable = self.payable_mana_abilities_before_instruction(player, subject, selected);
        // The announced cost is part of the instruction, not of the current
        // payable-source memo key. Apply that constraint to the cached offers.
        super::controlled_play::mana::retain(self, player, subject, selected, &mut payable);
        payable
    }

    pub(super) fn payable_mana_abilities_before_instruction(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        selected: &[ManaAbilityActivation],
    ) -> Vec<ManaAbilityActivation> {
        let key = super::payment_memo::key_for(self, player, subject, selected);
        if let Some(payable) = super::payment_memo::payable(&self.state, player, key) {
            if crate::state::verifying_memos() {
                let fresh =
                    self.payable_mana_abilities_for_subject_uncached(player, subject, selected);
                crate::state::check_memo("payable mana abilities", &payable, &fresh);
            }
            return payable;
        }
        let payable = self.payable_mana_abilities_for_subject_uncached(player, subject, selected);
        super::payment_memo::remember_payable(&self.state, player, key, &payable);
        payable
    }

    fn payable_mana_abilities_for_subject_uncached(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        selected: &[ManaAbilityActivation],
    ) -> Vec<ManaAbilityActivation> {
        let Some(mana) = self.mana_after_activations_for_subject(player, subject, selected) else {
            return Vec::new();
        };
        let Some(life) = self.life_after_mana_sources(player, selected) else {
            return Vec::new();
        };
        let permissions = self.mana_spend_permissions(player);
        let mut available = if selected.is_empty() {
            self.current_payment_mana_candidates(player, subject)
        } else {
            self.payment_mana_candidates(player, subject, true)
        };
        if !selected.is_empty()
            && let Some(mut probe) =
                sources::CountedPlanProbe::for_offers(self, player, subject, &available)
            && probe.retain_offers(selected, &mut available).is_err()
        {
            return Vec::new();
        }
        let dependent = delve::applies(self, player, subject).then(|| {
            selected
                .iter()
                .filter_map(|source| delve::from_mana_sacrifice(self, player, *source))
        });
        available
            .into_iter()
            .chain(dependent.into_iter().flatten())
            .filter(|activation| {
                self.mana_source_compatible_with_sequence(*activation, selected)
                    && self.mana_source_compatible_with_additional_cost(*activation)
                    && {
                        let cost = self.mana_source_life_cost(*activation);
                        cost == 0 || i64::from(cost) <= life
                    }
                    && self
                        .mana_activation_requirements(*activation)
                        .is_some_and(|requirements| {
                            requirements.is_empty()
                                || super::mana::spend_mana(
                                    &mana,
                                    &requirements,
                                    &self.mana_spend_kind_for_activation_source(activation.source),
                                    &permissions,
                                    self.unlimited_mana_for(player),
                                )
                                .is_some()
                        })
            })
            .collect()
    }

    fn mana_source_compatible_with_sequence(
        &self,
        activation: ManaAbilityActivation,
        selected: &[ManaAbilityActivation],
    ) -> bool {
        !selected.iter().any(|prior| {
            delve::source_key(*prior) == delve::source_key(activation)
                && !self.mana_source_repeats(activation)
                || !nested_sacrifice::may_share_source(self, *prior, activation)
                // A creature or artifact that pays by being tapped is not
                // also sacrificed: the tap comes after the mana abilities
                // (rules 601.2g and 601.2h).
                || convoke::is_tapping(*prior) && activation.sacrifice == Some(prior.source)
                // A card's mana ability moves it, so delve cannot also.
                || prior.source == activation.source && self.is_zone_card(prior.source)
                || (!delve::is_delve(activation)
                    && self.mana_activation_disposes_object(*prior, activation.source))
                || activation
                    .sacrifice
                    .is_some_and(|object| self.mana_activation_disposes_object(*prior, object))
        })
    }

    pub(super) fn source_activation_plan(
        &self,
        player: PlayerId,
        available: &[ManaAbilityActivation],
        sources: &[ManaAbilityActivation],
        mana: &mut Vec<ManaUnit>,
    ) -> Result<ManaSourcePaymentPlan, CommandRejection> {
        sources::prepare(self, player, available, sources, None, mana, None)
    }

    pub(super) fn source_activation_plan_for_subject(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        sources: &[ManaAbilityActivation],
        special_sources: &[crate::state::EffectId],
        rewards: Option<&super::PaymentTriggeredMana>,
        mana: &mut Vec<ManaUnit>,
    ) -> Result<ManaSourcePaymentPlan, CommandRejection> {
        // Only selected abilities need validation against the battlefield.
        // Forecast and special sources still contribute to an empty selection.
        let available = if sources.is_empty() {
            Vec::new()
        } else {
            let helpers = sources
                .iter()
                .filter(|source| waterbend::is_waterbend(**source))
                .count();
            if helpers != 0
                && helpers
                    > usize::try_from(waterbend::maximum(self, subject).unwrap_or(0))
                        .unwrap_or(usize::MAX)
            {
                return Err(CommandRejection::CannotPay);
            }
            self.payment_mana_candidates(
                player,
                subject,
                sources
                    .iter()
                    .any(|activation| activation.sacrifice.is_some()),
            )
        };
        let mut plan = sources::prepare(
            self,
            player,
            &available,
            sources,
            rewards,
            mana,
            Some(subject),
        )?;
        super::life_paid_mana::extend_payment_sources(
            self,
            player,
            special_sources,
            mana,
            &mut plan.mutations,
        )?;
        Ok(plan)
    }

    pub(super) fn requirements_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<ManaRequirement>> {
        self.requirements_with_static_modifiers(subject, choices)
            .map(|(requirements, _)| requirements)
    }

    pub(super) fn requirements_options_with_static_modifiers(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<
        Vec<(
            Vec<ManaRequirement>,
            super::cost_increase::AppliedStaticCostModifiers,
        )>,
    > {
        let (super::in_flight::InFlightSubject::Cast(object)
        | super::in_flight::InFlightSubject::CastBack(object)) = subject
        else {
            if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
                && choices.offered.is_none()
                && self.activation_has_generic_hybrid(activation)
            {
                return Some(
                    self.phyrexian_payment_options(subject, choices)?
                        .into_iter()
                        .filter(|(_, _, life)| *life == 0)
                        .map(|(requirements, modifiers, _)| (requirements, modifiers))
                        .collect(),
                );
            }
            return Some(vec![
                self.requirements_with_static_modifiers(subject, choices)?,
            ]);
        };
        self.spell_requirements_options_for_subject(subject, object, choices)?
            .into_iter()
            .map(|mut requirements| {
                let modifiers =
                    self.apply_static_cost_modifiers(subject, choices, &mut requirements)?;
                Some((requirements, modifiers))
            })
            .collect()
    }

    pub(super) fn locked_activation_mana_cost_for_source(
        &self,
        source: ObjectId,
        ability: &vizier_content_magic::AbilityDefinition,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    ) -> Option<Vec<ManaRequirement>> {
        let object_mana_cost = self.activation_dynamic_mana_cost(source, ability);
        self.pack
            .locked_activation_mana_cost_for_object(ability, variables, object_mana_cost)
    }

    pub(super) fn activation_dynamic_mana_cost(
        &self,
        source: ObjectId,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> Option<vizier_content_magic::CostExprId> {
        let dynamic = ability
            .activation
            .as_ref()
            .and_then(|activation| activation.dynamic_mana_cost)?;
        let object = match dynamic {
            vizier_content_magic::ActivationManaCost::AttachedObjectManaCost
            | vizier_content_magic::ActivationManaCost::Waterbend => {
                self.rules_query().attached_object(source)?
            }
            vizier_content_magic::ActivationManaCost::SourceObjectManaCost
            | vizier_content_magic::ActivationManaCost::SourceObjectManaValue => {
                // A split card's mana cost in a graveyard includes both halves;
                // the face-cost lookup cannot yet represent their combination.
                if self
                    .pack
                    .split_halves(self.card_definition(source)?)
                    .is_some()
                {
                    return None;
                }
                source
            }
        };
        self.rules_query()
            .payable_reference_face_mana_cost(&ObjectReference::Live(object))
    }

    pub(super) fn phyrexian_life_payment_plan(
        &self,
        player: PlayerId,
        activation: super::AbilityActivation,
        choices: &StackChoices,
        selected: &[ManaAbilityActivation],
        selected_special: &[crate::state::EffectId],
        protected_sources: &[ObjectId],
    ) -> Option<(Vec<ManaAbilityActivation>, u32)> {
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        self.phyrexian_payment_options(subject, choices)?
            .into_iter()
            .rev()
            .find_map(|(requirements, _, life)| {
                if life == 0
                    || self.player(player)?.life.get() < i64::from(life)
                    || !self.can_pay_subject_life(player, u64::from(life), subject)
                {
                    return None;
                }
                let sources = self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
                    player,
                    subject,
                    &requirements,
                    selected,
                    selected_special,
                    protected_sources,
                )?;
                Some((sources, life))
            })
    }

    pub(super) fn requirements_with_static_modifiers(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<(
        Vec<ManaRequirement>,
        super::cost_increase::AppliedStaticCostModifiers,
    )> {
        if let Some(request) = super::resolution_evaluation::mana_payment::current(self) {
            return Some((
                request.cost.clone(),
                super::cost_increase::AppliedStaticCostModifiers::default(),
            ));
        }
        if let InFlightSubject::ActivatedAbility(activation) = subject
            && super::morph::is_cast_subject(self, activation)
        {
            let caster = self
                .in_flight
                .as_ref()
                .filter(|action| action.subject == subject)
                .map(|action| action.meta.player)
                .or_else(|| self.priority_holder())?;
            return Some((
                super::spell_change::face_down_requirements(self, caster, activation.source)?,
                super::cost_increase::AppliedStaticCostModifiers::default(),
            ));
        }
        let mut requirements = match subject {
            // An offer of {0} replaces the keyword cost (rule 118.9).
            subject if super::keyword_offer::replaces(subject, choices) => Some(Vec::new()),
            super::in_flight::InFlightSubject::Cast(object) => {
                self.spell_requirements(object, choices)
            }
            super::in_flight::InFlightSubject::CastBack(object) => self
                .spell_requirements_options_for_subject(subject, object, choices)
                .and_then(|options| options.into_iter().next()),
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
                .and_then(|ability| {
                    self.locked_activation_mana_cost_for_source(
                        activation.source,
                        ability,
                        &choices.variables,
                    )
                }),
            super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                super::counter_unless_paid::resolution_ability_requirements(self, object)
                    .or_else(|| {
                        super::draw_choose_cards_pay_life::payment_life(self, subject)
                            .map(|_| Vec::new())
                    })
                    .or_else(|| {
                        super::combat_target_payment::current_payment(self, object)
                            .map(|payment| payment.requirements())
                    })
                    .or_else(|| super::triggers::destroy_unless_paid::requirements(self, object))
                    .or_else(|| {
                        super::triggers::each_player_damage_payment::requirements(
                            self, object, choices,
                        )
                    })
                    .or_else(|| {
                        self.ability_for_subject(InFlightSubject::ResolutionAbility(object))
                            .and_then(|ability| {
                                self.pack
                                    .locked_resolution_mana_cost(ability, choices)
                                    .or_else(|| {
                                        self.dynamic_resolution_payment_requirements(
                                            object, choices,
                                        )
                                    })
                            })
                    })
            }
            super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                if let Some(payment) = super::destruction_payment::current_payment(self, object) {
                    Some(vec![ManaRequirement::Generic(CheckedI64::new(
                        payment.cost,
                    ))])
                } else if let Some(payment) =
                    super::combat_target_payment::current_payment(self, object)
                {
                    Some(vec![ManaRequirement::Generic(CheckedI64::new(
                        payment.level,
                    ))])
                } else {
                    super::resolution_staged_spell::requirements(self, object)
                        .map(|(_, requirements)| requirements)
                        .or_else(|| {
                            super::repeated_graveyard_choice::current_payment_requirements(
                                self, object,
                            )
                        })
                        .or_else(|| {
                            super::counter_unless_paid::current(self, object).map(|payment| {
                                if payment.pays_life() {
                                    Vec::new()
                                } else {
                                    vec![ManaRequirement::Generic(payment.amount)]
                                }
                            })
                        })
                }
            }
            super::in_flight::InFlightSubject::PlayLand(_)
            | super::in_flight::InFlightSubject::TurnUntap(_)
            | super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::in_flight::InFlightSubject::TurnBoundary
            | super::in_flight::InFlightSubject::ReturnEntry(_)
            | super::in_flight::InFlightSubject::OpeningHand
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment => None,
            InFlightSubject::CombatDeclaration => {
                super::combat_declaration_payment::requirements(self)
            }
            super::in_flight::InFlightSubject::SpecialAction(effect) => {
                super::effect_action::payment_permission(self, effect)
                    .map(|permission| permission.requirements)
            }
        }?;
        let modifiers = self.apply_static_cost_modifiers(subject, choices, &mut requirements)?;
        Some((requirements, modifiers))
    }

    pub(super) fn dynamic_resolution_payment_requirements(
        &self,
        object: vizier_core::ObjectId,
        choices: &StackChoices,
    ) -> Option<Vec<ManaRequirement>> {
        let ability = self.rules_query().resolution_ability(object)?;
        let definition = self.pack.catalog().ability(ability.definition)?;
        let vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(expression) =
            &definition.resolution_payment.as_ref()?.cost
        else {
            return None;
        };
        let amount = super::resolution_number::evaluate(
            self.rules_query(),
            expression,
            super::resolution_number::NumberInputs {
                choices,
                activation_choices: Some(&ability.choices),
                source: Some(&ability.source),
                captured: Some(&ability.captured),
            },
        )?;
        if matches!(
            expression,
            vizier_content_magic::ResolutionNumberExpression::SourcePower
        ) {
            return Some(vec![ManaRequirement::Generic(amount.max(0).into())]);
        }
        (amount >= 0).then(|| vec![ManaRequirement::Generic(amount.into())])
    }

    pub(super) fn target_count_cost_increase_amount(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<crate::state::GameInt> {
        let Some(ability) = self.ability_for_subject(subject) else {
            return Some(crate::state::GameInt::ZERO);
        };
        let Some(increase) = &ability.target_count_cost_increase else {
            return Some(crate::state::GameInt::ZERO);
        };
        let multiplier = i64::try_from(
            target_count(choices)?.saturating_sub(usize::from(increase.free_targets)),
        )
        .ok()?;
        self.pack
            .locked_target_count_cost(ability, &choices.variables)?
            .into_iter()
            .try_fold(crate::state::GameInt::ZERO, |total, requirement| {
                let amount = requirement_amount(scale_requirement(requirement, multiplier)?);
                total.checked_add(amount).ok()
            })
    }

    pub(super) fn subject_can_pay(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        if choices.modes.is_empty() && super::spree::has_cost(self, subject) {
            return super::spree::can_pay_unannounced(self, player, subject, choices);
        }
        if super::graveyard_power_cast::has_payable_election(self, player, subject, choices) {
            return true;
        }
        let reserved_tap = super::graveyard_power_cast::selected_tap(self, subject, choices);
        let help = waterbend::form_help(self, player, subject, choices);
        if !self.additional_costs_have_completion(player, subject, choices) {
            return false;
        }
        let choices =
            super::additional_cost::behold::preflight_choices(self, player, subject, choices);
        let covered = |requirements: &[ManaRequirement]| {
            let requirements = &waterbend::without_help(requirements, help);
            self.subject_pool_can_pay_requirements(player, subject, requirements)
                || self
                    .payment_plan(
                        player,
                        subject,
                        requirements,
                        PlanSources {
                            reserved_tap,
                            ..PlanSources::default()
                        },
                        PlanGoal::Check,
                    )
                    .is_some()
                || nested_sacrifice::can_pay(self, player, subject, requirements, reserved_tap)
                || self.can_pay_with_special_sources(player, subject, requirements)
                || (self.pack.has_assist()
                    && assist::could_pay(self, player, subject, requirements))
        };
        self.requirements_options_with_static_modifiers(subject, &choices)
            .is_some_and(|options| {
                options
                    .iter()
                    .any(|(requirements, _)| covered(requirements))
            })
            || self.payable_with_spell_life(player, subject, &choices, &covered)
            || self.activation_pays_with_life(player, subject, &choices)
    }

    /// Whether an activation is payable with life for a Phyrexian symbol,
    /// also when its cost has an X (rule 107.4f).
    fn activation_pays_with_life(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        matches!(subject, InFlightSubject::ActivatedAbility(activation)
            if self
                .phyrexian_life_payment_plan(player, activation, choices, &[], &[], &[])
                .is_some())
    }

    pub(super) fn subject_pool_can_pay_requirements(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        requirements: &[ManaRequirement],
    ) -> bool {
        let Some(player_state) = self.player(player) else {
            return false;
        };
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        super::mana::spend_mana(
            &player_state.mana,
            requirements,
            &self.mana_spend_kind_for_subject(subject),
            &permissions,
            self.unlimited_mana_for(player),
        )
        .is_some()
    }

    /// Whether the subject's cost takes no mana from the pool -- none at
    /// all, or only kinds the player has without limit -- so committing it
    /// needs no choice. Floating mana is spent only as the payer chooses, so
    /// a cost the pool could pay still asks.
    pub(super) fn subject_cost_is_free(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        let Some(requirements) = self.requirements_for_subject(subject, choices) else {
            return false;
        };
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        super::mana::spend_mana(
            &[],
            &requirements,
            &self.mana_spend_kind_for_subject(subject),
            &permissions,
            self.unlimited_mana_for(player),
        )
        .is_some()
    }
}

include!("payment_spend_kind.rs");

include!("payment_pending.rs");

include!("payment_program_inputs.rs");

#[cfg(test)]
mod tests;
