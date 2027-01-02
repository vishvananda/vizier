//! Activating a mana ability outside a payment (605.3a).
//!
//! A mana ability with a mana cost is paid as any cost is: activating it
//! follows 602.2, whose payment is 601.2g-h, so its payment is asked for and
//! the payer chooses the floating mana and sources that pay it. The ability
//! adds its mana when that payment commits. One without a mana cost adds its
//! mana at once.

use super::activation::ActivationSourceCostError;
use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject, SuspendedManaAbility};
use super::mana::spend_mana;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, TriggeredManaSelection,
};
use crate::state::{
    LastKnownId, MagicEventKind, ObjectReference, ObjectRole, RulesSource, StackChoices, ZoneKind,
};

/// Why a commit was refused, before anything changed.
#[derive(Debug)]
pub(crate) enum Refusal {
    Rejected(CommandRejection),
    Faulted(EngineFault),
}

impl Refusal {
    pub(crate) fn outcome(self) -> MagicOutcome {
        match self {
            Self::Rejected(rejection) => rejected(rejection),
            Self::Faulted(fault) => faulted(fault),
        }
    }
}

const fn ability_activation(selected: ManaAbilityActivation) -> AbilityActivation {
    AbilityActivation {
        source: selected.source,
        ability_ordinal: selected.ability_ordinal,
    }
}

impl MagicEngine {
    pub(super) fn activate_mana_ability(
        &mut self,
        meta: MagicCommandMeta,
        selected: ManaAbilityActivation,
    ) -> MagicOutcome {
        self.activate_mana_ability_inner(meta, selected, None)
    }

    pub(super) fn activate_mana_ability_with_triggered_mana(
        &mut self,
        meta: MagicCommandMeta,
        selected: ManaAbilityActivation,
        accepted: &[TriggeredManaSelection],
    ) -> MagicOutcome {
        self.activate_mana_ability_inner(meta, selected, Some(accepted))
    }

    fn activate_mana_ability_inner(
        &mut self,
        meta: MagicCommandMeta,
        selected: ManaAbilityActivation,
        accepted_triggered_mana: Option<&[TriggeredManaSelection]>,
    ) -> MagicOutcome {
        if accepted_triggered_mana.is_none()
            && let Some(outcome) = self.try_commit_settled_mana_tap(meta, selected)
        {
            return outcome;
        }
        let object = selected.source;
        if selected.sacrifice.is_some() {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        if self.priority_holder() != Some(meta.player) {
            return rejected(CommandRejection::NoPriority);
        }
        let needs_activation = self
            .effective_mana_ability_definition(object, selected.ability_ordinal)
            .is_some_and(|ability| {
                super::activation::mana_ability_needs_activation(self.pack.catalog(), ability)
            });
        if !needs_activation
            && !self.mana_activation_listed(
                meta.player,
                &self.available_priority_mana_abilities(meta.player),
                selected,
            )
        {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        let Some(object_state) = self.state.objects().get(object) else {
            return rejected(CommandRejection::UnknownObject);
        };
        let held = match &object_state.role {
            ObjectRole::Permanent(_) => {
                object_state.location == self.location(ZoneKind::Battlefield, None)
                    && (self.controller(object) == Some(meta.player)
                        || (!self.state.effects().is_empty()
                            && self
                                .effective_mana_ability_definition(object, selected.ability_ordinal)
                                .is_some_and(|ability| {
                                    self.rules_query()
                                        .other_mana_permission(meta.player, object, ability)
                                        .is_some()
                                })))
            }
            // A card's ability can function outside the battlefield (rule
            // 113.6). Its zones are checked with its costs below.
            ObjectRole::ZoneCard => self.owner(object) == Some(meta.player),
            ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        };
        if !held {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        let Some(ability) =
            self.effective_mana_ability_definition(object, selected.ability_ordinal)
        else {
            return rejected(CommandRejection::NotManaLand);
        };
        if !self.activation_source_can_pay(meta.player, ability_activation(selected), ability) {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        let subject = InFlightSubject::ActivatedAbility(ability_activation(selected));
        if needs_activation {
            let divided = self.divided_counter_choices(selected);
            let asks_x = divided.is_none() && self.subject_has_variable_cost(subject);
            let choices = divided.unwrap_or_default();
            if !asks_x && !self.additional_costs_have_completion(meta.player, subject, &choices) {
                return rejected(CommandRejection::CannotPay);
            }
            let Ok(mana_kind_choices) = self.effective_mana_ability_kind_choices_for(
                meta.player,
                object,
                selected.ability_ordinal,
            ) else {
                return rejected(CommandRejection::ManaSourceUnavailable);
            };
            if mana_kind_choices.is_empty() != selected.mana_kind.is_none()
                || selected.mana_kind.is_some_and(|kind| {
                    !self.mana_pick_offered(
                        meta.player,
                        object,
                        selected.ability_ordinal,
                        &mana_kind_choices,
                        kind,
                    )
                })
            {
                return rejected(CommandRejection::ManaSourceUnavailable);
            }
            let mana_ability = SuspendedManaAbility {
                activation: selected,
                triggered_mana: None,
                next_mana_trigger: None,
                payment_resume: None,
            };
            if asks_x {
                let outcome =
                    self.suspend_activation_for_variables(meta, ability_activation(selected));
                return self.carry_mana_ability(outcome, mana_ability);
            }
            if self.subject_cost_is_free(meta.player, subject, &choices)
                && !self.subject_requires_cost_choice(subject)
            {
                return self.finish_activation_with_sources(
                    meta,
                    ability_activation(selected),
                    &choices,
                    &[],
                    selected.mana_kind,
                    false,
                );
            }
            let outcome = self.suspend_subject_for_payment(meta, subject, &choices);
            return self.carry_mana_ability(outcome, mana_ability);
        }
        if let Some(accepted) = accepted_triggered_mana {
            match self.mana_trigger_elections_valid(meta.player, selected, accepted) {
                Ok(true) => {}
                Ok(false) => return rejected(CommandRejection::ManaSourceUnavailable),
                Err(error) => return faulted(error),
            }
        }
        let mana_ability = SuspendedManaAbility {
            activation: selected,
            triggered_mana: accepted_triggered_mana.map(<[_]>::to_vec),
            next_mana_trigger: None,
            payment_resume: None,
        };
        let Some(requirements) = self.mana_activation_requirements(selected) else {
            return faulted(EngineFault::ManaAbilityShape);
        };
        let free = requirements.is_empty()
            || spend_mana(
                &[],
                &requirements,
                &self.mana_spend_kind_for_activation_source(object),
                &self.mana_spend_permissions_for_subject(meta.player, subject),
                self.unlimited_mana_for(meta.player),
            )
            .is_some();
        if free {
            if accepted_triggered_mana.is_none() {
                match self.mana_trigger_questions(meta.player, selected) {
                    Ok(questions) if !questions.is_empty() => {
                        return self.suspend_for_mana_trigger(meta, mana_ability, &questions[0]);
                    }
                    Ok(_) => {}
                    Err(error) => return faulted(error),
                }
            }
            return self.commit_mana_ability(meta, &mana_ability, None, &[]);
        }
        let outcome = self.suspend_subject_for_payment(meta, subject, &StackChoices::default());
        self.carry_mana_ability(outcome, mana_ability)
    }

    fn suspend_for_mana_trigger(
        &mut self,
        meta: MagicCommandMeta,
        mut mana_ability: SuspendedManaAbility,
        question: &super::mana_activation_triggers::ManaTriggerQuestion,
    ) -> MagicOutcome {
        let subject =
            InFlightSubject::ActivatedAbility(ability_activation(mana_ability.activation));
        let mut cursor = match InFlightAction::for_subject_modes(
            &self.state,
            meta,
            subject,
            1,
            1,
            question.mode_ids(),
        ) {
            Ok(cursor) => cursor,
            Err(error) => return faulted(error),
        };
        mana_ability.triggered_mana = Some(Vec::new());
        mana_ability.next_mana_trigger = Some(0);
        cursor.mana_ability = Some(Box::new(mana_ability));
        cursor.refresh_hash();
        self.in_flight = Some(cursor);
        self.current_mana_trigger_outcome()
    }

    fn current_mana_trigger_outcome(&self) -> MagicOutcome {
        self.pending_mode_decision().map_or_else(
            || faulted(EngineFault::InvalidInFlightModes),
            MagicOutcome::SuspendedModes,
        )
    }

    pub(super) fn active_mana_trigger_question(
        &self,
        cursor: &InFlightAction,
    ) -> Result<Option<super::mana_activation_triggers::ManaTriggerQuestion>, EngineFault> {
        let Some(ability) = cursor.mana_ability.as_deref() else {
            return Ok(None);
        };
        let Some(index) = ability.next_mana_trigger else {
            return Ok(None);
        };
        let Some(accepted) = &ability.triggered_mana else {
            return Err(EngineFault::InvalidInFlightModes);
        };
        let available = if ability.payment_resume.is_some() {
            if !super::payment::resolution_mana::can_interrupt(self, cursor) {
                return Err(EngineFault::InvalidInFlightModes);
            }
            self.available_mana_abilities_for_subject(cursor.decision_player, cursor.subject)
        } else {
            if cursor.subject
                != InFlightSubject::ActivatedAbility(ability_activation(ability.activation))
                || cursor.decision_player != cursor.meta.player
            {
                return Err(EngineFault::InvalidInFlightModes);
            }
            self.available_priority_mana_abilities(cursor.decision_player)
        };
        if !self.mana_activation_listed(cursor.decision_player, &available, ability.activation) {
            return Err(EngineFault::InvalidInFlightModes);
        }
        let mut questions = self
            .mana_trigger_questions(cursor.decision_player, ability.activation)?
            .into_iter();
        let mut scanned = accepted.iter().peekable();
        for _ in 0..index {
            let question = questions.next().ok_or(EngineFault::InvalidInFlightModes)?;
            if scanned.peek().is_some_and(|answer| {
                question
                    .options
                    .iter()
                    .any(|(option, _)| option.as_ref() == Some(*answer))
            }) {
                scanned.next();
            } else if question.options.iter().all(|(option, _)| option.is_some()) {
                return Err(EngineFault::InvalidInFlightModes);
            }
        }
        if scanned.next().is_some() {
            return Err(EngineFault::InvalidInFlightModes);
        }
        questions
            .next()
            .map(Some)
            .ok_or(EngineFault::InvalidInFlightModes)
    }

    pub(super) fn resume_mana_trigger(
        &mut self,
        answer: MagicCommandMeta,
        mode: crate::state::ModeId,
    ) -> MagicOutcome {
        let original = self.in_flight.as_ref().expect("mana trigger cursor");
        let mut ability = original
            .mana_ability
            .as_deref()
            .expect("mana trigger ability")
            .clone();
        let index = ability.next_mana_trigger.expect("mana trigger index");
        let questions =
            match self.mana_trigger_questions(original.decision_player, ability.activation) {
                Ok(questions) => questions,
                Err(error) => return faulted(error),
            };
        let Some((choice, _)) = mode
            .0
            .checked_sub(1)
            .and_then(|ordinal| questions.get(index as usize)?.options.get(ordinal as usize))
        else {
            return rejected(CommandRejection::IllegalModeDecision);
        };
        if let Some(choice) = choice {
            ability
                .triggered_mana
                .as_mut()
                .expect("mana trigger elections")
                .push(*choice);
        }
        if let Some(next_index) = index.checked_add(1)
            && let Some(next) = questions.get(next_index as usize)
        {
            ability.next_mana_trigger = Some(next_index);
            let mut next_cursor = original.clone();
            if let Err(error) = next_cursor.advance_mana_trigger(ability, next.mode_ids()) {
                return faulted(error);
            }
            self.in_flight = Some(next_cursor);
            return self.current_mana_trigger_outcome();
        }
        if ability.payment_resume.is_some() {
            return super::payment::resolution_mana::commit_triggered(self, answer, &ability);
        }
        ability.next_mana_trigger = None;
        let meta = original.meta;
        let rollback = self.in_flight.take();
        let outcome = self.commit_mana_ability(meta, &ability, None, &[]);
        if outcome.refused() {
            self.in_flight = rollback;
        }
        outcome
    }

    /// Records on the payment or choice `outcome` suspended which mana
    /// ability it is for, so the ability adds what it was activated to add.
    fn carry_mana_ability(
        &mut self,
        outcome: MagicOutcome,
        mana_ability: SuspendedManaAbility,
    ) -> MagicOutcome {
        let (MagicOutcome::SuspendedPayment(_) | MagicOutcome::SuspendedVariables(_)) = outcome
        else {
            return outcome;
        };
        let Some(in_flight) = self.in_flight.as_mut() else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        in_flight.mana_ability = Some(Box::new(mana_ability));
        in_flight.refresh_hash();
        match outcome {
            MagicOutcome::SuspendedPayment(_) => self.pending_payment().map_or_else(
                || faulted(EngineFault::PaymentProjection),
                MagicOutcome::SuspendedPayment,
            ),
            _ => self.pending_variable_decision().map_or_else(
                || faulted(EngineFault::InvalidInFlightCursor),
                MagicOutcome::SuspendedVariables,
            ),
        }
    }

    /// Commits the payment in flight for `mana_ability`, with the sources
    /// `sources` chosen for it.
    pub(super) fn finish_mana_ability_payment(
        &mut self,
        meta: MagicCommandMeta,
        mana_ability: &SuspendedManaAbility,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        let selected = mana_ability.activation;
        let needs_activation = self
            .effective_mana_ability_definition(selected.source, selected.ability_ordinal)
            .is_some_and(|ability| {
                super::activation::mana_ability_needs_activation(self.pack.catalog(), ability)
            });
        if needs_activation {
            return self.finish_activation_with_sources(
                meta,
                ability_activation(selected),
                choices,
                sources,
                selected.mana_kind,
                false,
            );
        }
        let suspended = self.in_flight.take();
        if let Some(value) = &suspended
            && (!super::command::same_transaction(value.meta, meta)
                || value.subject != InFlightSubject::ActivatedAbility(ability_activation(selected)))
        {
            self.in_flight = suspended;
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        self.commit_mana_ability(meta, mana_ability, suspended, sources)
    }

    /// Adds `mana_ability`'s mana, paying its cost with the floating mana
    /// the payment `suspended` chose and what `sources` make; with no
    /// payment, the cost takes no mana.
    fn commit_mana_ability(
        &mut self,
        meta: MagicCommandMeta,
        mana_ability: &SuspendedManaAbility,
        suspended: Option<InFlightAction>,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        match self.plan_mana_ability(meta, mana_ability, suspended.as_ref(), sources) {
            Ok((plan, source)) => {
                let observations = plan.mana_activations.clone();
                super::mana_damage::retain_cursor(self, &observations, suspended.as_ref());
                let outcome = self.commit_plan(meta, source, plan);
                if outcome.refused() {
                    self.in_flight = suspended;
                }
                outcome
            }
            Err(refusal) => {
                self.in_flight = suspended;
                refusal.outcome()
            }
        }
    }

    pub(super) fn direct_mana_damage_history(
        &self,
        meta: MagicCommandMeta,
        activation: ManaAbilityActivation,
        visit: impl FnMut(
            &super::query::RulesQuery<'_>,
            &super::mana_damage::BoundaryDamageSelection,
        ) -> Result<(), EngineFault>,
    ) -> Result<Box<super::mana_damage::BoundaryDamageProgress>, EngineFault> {
        let ability = SuspendedManaAbility {
            activation,
            triggered_mana: None,
            next_mana_trigger: None,
            payment_resume: None,
        };
        let (plan, source) = self
            .plan_mana_ability(meta, &ability, None, &[])
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let super::mana_damage::Plan::Choice(_, progress) =
            super::mana_damage::prepare_with_history(self, meta, &source, plan, visit)?
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        Ok(progress)
    }

    fn plan_mana_ability(
        &self,
        meta: MagicCommandMeta,
        mana_ability: &SuspendedManaAbility,
        suspended: Option<&InFlightAction>,
        sources: &[ManaAbilityActivation],
    ) -> Result<(BoundaryPlan, RulesSource), Refusal> {
        let selected = mana_ability.activation;
        let object = selected.source;
        let subject = InFlightSubject::ActivatedAbility(ability_activation(selected));
        let ability = self
            .effective_mana_ability_definition(object, selected.ability_ordinal)
            .ok_or(Refusal::Rejected(CommandRejection::NotManaLand))?;
        let activation = ability
            .activation
            .as_ref()
            .ok_or(Refusal::Faulted(EngineFault::ManaAbilityShape))?;
        if self
            .mana_production_for(meta.player, selected)
            .map_err(Refusal::Faulted)?
            == super::payment::ManaProductionQuery::UnavailableChoice
        {
            return Err(Refusal::Rejected(CommandRejection::ManaSourceUnavailable));
        }
        let selection = ability_activation(selected);
        let can_pay = if suspended.is_some() {
            self.begun_activation_can_pay(meta.player, selection, ability)
        } else {
            self.activation_source_can_pay(meta.player, selection, ability)
        };
        if !can_pay {
            return Err(Refusal::Rejected(CommandRejection::ManaSourceUnavailable));
        }
        let requirements = self
            .mana_activation_requirements(selected)
            .ok_or(Refusal::Faulted(EngineFault::ManaAbilityShape))?;
        let before_mana = self
            .player(meta.player)
            .ok_or(Refusal::Rejected(CommandRejection::UnknownPlayer))?
            .mana
            .clone();
        let floating = if suspended.is_some() {
            self.chosen_floating(suspended, meta.player)
                .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?
        } else {
            super::mana_floating::Floating {
                chosen: Vec::new(),
                kept: before_mana.clone(),
            }
        };
        let mut payable = floating.chosen;
        let special_sources =
            suspended.map_or(&[][..], |value| value.activated_special_mana.as_slice());
        let mut source_plan = self
            .source_activation_plan_for_subject(
                meta.player,
                subject,
                sources,
                special_sources,
                suspended.map(|cursor| &cursor.source_mana_rewards),
                &mut payable,
            )
            .map_err(Refusal::Rejected)?;
        let remaining = if requirements.is_empty() {
            payable
        } else {
            spend_mana(
                &payable,
                &requirements,
                &self.mana_spend_kind_for_activation_source(object),
                &self.mana_spend_permissions_for_subject(meta.player, subject),
                self.unlimited_mana_for(meta.player),
            )
            .ok_or(Refusal::Rejected(CommandRejection::CannotPay))?
            .remaining
        };
        let mut produced_mana = self
            .checked_mana_units_with_triggered_mana_choices(
                meta.player,
                selected,
                mana_ability.triggered_mana.as_deref(),
            )
            .map_err(Refusal::Faulted)?;
        self.append_mana_followups(meta.player, selected, None, &mut source_plan.mutations)
            .map_err(Refusal::Faulted)?;
        self.append_activation_tracking(
            meta.player,
            super::AbilityActivation {
                source: object,
                ability_ordinal: selected.ability_ordinal,
            },
            ability,
            &mut source_plan.mutations,
        );
        if let Some(cost) = activation.source_counter_cost
            && super::source_counter::pay_cost(self, object, cost, &mut source_plan.mutations)
                .is_err()
        {
            return Err(Refusal::Rejected(CommandRejection::CannotPay));
        }
        self.plan_activation_source_symbol(object, activation, Some(meta.player), &mut source_plan)
            .map_err(|error| match error {
                ActivationSourceCostError::CannotPay => {
                    Refusal::Rejected(CommandRejection::CannotPay)
                }
                ActivationSourceCostError::Fault(fault) => Refusal::Faulted(fault),
            })?;
        self.apply_mana_ability_counter_changes(
            meta.player,
            selected,
            None,
            &mut source_plan.mutations,
        )
        .map_err(Refusal::Faulted)?;
        let mut mutations = source_plan.mutations;
        let mut zone_change_batches = source_plan.zone_change_batches;
        let disposition = self
            .mana_source_disposition(meta.player, selected, activation.source_disposition)
            .map_err(Refusal::Faulted)?;
        let leaves = disposition.leaves_battlefield();
        if leaves {
            let Some(request) = self
                .activation_source_disposition_request(object, disposition)
                .map_err(|_| Refusal::Faulted(EngineFault::ManaAbilityShape))?
            else {
                return Err(Refusal::Rejected(CommandRejection::CannotPay));
            };
            // The sources' own departures come first and take the last known
            // entries before this one.
            let last_known = self
                .state
                .last_known
                .len()
                .checked_add(zone_change_batches.len())
                .and_then(|index| u32::try_from(index).ok())
                .map(LastKnownId::from_index)
                .ok_or(Refusal::Faulted(EngineFault::ZoneChange))?;
            for unit in &mut produced_mana {
                if unit.source == ObjectReference::Live(object) {
                    unit.source = ObjectReference::LastKnown(last_known);
                }
            }
            zone_change_batches.push(vec![request]);
        }
        let mut after_mana = floating.kept;
        after_mana.extend(remaining);
        after_mana.extend(produced_mana);
        let mana_change = MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: after_mana,
        };
        let mut after = Vec::new();
        if zone_change_batches.is_empty() {
            mutations.push(mana_change);
        } else {
            after.push(mana_change);
        }
        after.push(self.reset_priority_mutation(meta.player));
        let mut mana_activations = source_plan.mana_activations;
        mana_activations.push(super::command::ManaActivationObservation {
            address: self.state.active_flow_address(),
            player: meta.player,
            activation: selected,
        });
        Ok((
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: mutations,
                before_zone_change_batches: Vec::new(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                ordered_draws: Vec::new(),
                draws: Vec::new(),
                random_discards: Vec::new(),
                zone_change_batches,
                post_zone_change_library_edits: Vec::new(),
                after,
                mana_activations,
            },
            RulesSource::Object(ObjectReference::Live(object)),
        ))
    }
}
