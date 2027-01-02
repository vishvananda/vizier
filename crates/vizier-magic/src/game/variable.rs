#[path = "variable_graveyards.rs"]
mod graveyards;
#[path = "variable_reduced.rs"]
mod reduced;
pub(in crate::game) use graveyards::graveyard_defined_x;

use std::collections::BTreeMap;

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTargetDecision, PendingVariable, PendingVariableDecision, VariableSelection,
};
use crate::state::{
    ObjectRole, StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId, VariableId,
};

pub(in crate::game) fn activation_minimum_x(
    engine: &MagicEngine,
    ability: &vizier_content_magic::AbilityDefinition,
) -> i64 {
    if ability
        .traits
        .contains(&vizier_content_magic::AbilityTrait::XNotZero)
    {
        return 1;
    }
    i64::from(
        ability
            .programs
            .resolution
            .and_then(|program| engine.pack.catalog().program(program))
            .is_some_and(|program| {
                vizier_content_magic::is_library_selection_draw_replacement(program)
                    || vizier_content_magic::library_mill_walk::matches_program(program)
            }),
    )
}

pub(in crate::game) fn minimum_x(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> i64 {
    let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
        return 0;
    };
    engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
        .map_or(0, |ability| activation_minimum_x(engine, ability))
}

/// The values of an X that the text of an activation states (rule 107.3c).
/// There are none when X has no value and cannot be paid.
struct StatedRange(Option<PendingVariable>);

impl MagicEngine {
    /// Expose only cancellation outcomes the native variable owner admits.
    pub(super) fn variable_choice_can_cancel(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        use super::in_flight::InFlightSubject;
        if let Some(bid) = super::resolution_evaluation::bidding::pending(self) {
            return bid.fixed_zero
                || bid
                    .turns
                    .iter()
                    .any(|turn| matches!(turn.action, crate::state::BidAction::Offer(_)));
        }
        match subject {
            InFlightSubject::ResolutionAbility(object)
                if super::chosen_life_payment::is_payment(self.rules_query(), object) =>
            {
                super::chosen_life_payment::can_decline(self.rules_query(), object)
            }
            InFlightSubject::ResolutionAbility(object) => {
                super::resolution_resource_payment::has_number_payment(self.rules_query(), object)
                    || super::resolution_payment_stage::offers_any_amount(
                        self.rules_query(),
                        object,
                    )
                    || self
                        .resolution_stored_integer_choice(object)
                        .is_ok_and(|choice| choice.is_some_and(|choice| choice.optional))
            }
            InFlightSubject::ResolutionSpell(_) => false,
            _ => !super::controlled_play::is_instructed_cast(self, subject),
        }
    }

    pub(super) fn subject_has_variable_cost(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        if matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) && super::cascade::is_free_cast(self, subject.object())
        {
            return false;
        }
        // An offered price fixes X at zero unless it contains X itself.
        if super::offered_cost::elected(self, subject.object()).is_some()
            && super::flashback::variable_election(self, subject).is_none()
            || super::play_permission::price(
                self,
                subject.object(),
                matches!(subject, super::in_flight::InFlightSubject::CastBack(_)),
                &StackChoices::default(),
            )
            .is_some()
        {
            return false;
        }
        if let Some(variable) = super::casting_form::variable_cost(self, subject) {
            return variable;
        }
        match subject {
            super::in_flight::InFlightSubject::Cast(object) => {
                if super::web_slinging::selected(self, object) {
                    return super::web_slinging::variable_cost(self, object);
                }
                if super::surge::selected(self, object) {
                    return super::surge::variable_cost(self, object);
                }
                if super::freerunning::selected(self, object) {
                    return super::freerunning::variable_cost(self, object);
                }
                if super::prowl::selected(self, object) {
                    return super::prowl::variable_cost(self, object);
                }
                if super::spectacle::selected(self, object) {
                    return super::spectacle::variable_cost(self, object);
                }
                if super::blitz::selected(self, object) {
                    return super::blitz::variable_cost(self, object);
                }
                if super::sneak::selected(self, object) {
                    return super::sneak::variable_cost(self, object);
                }
                if super::bestow::selected(self, object) {
                    return super::bestow::variable_cost(self, object);
                }
                super::madness_variable::has_variable_cost(self, object).unwrap_or_else(|| {
                    self.selected_spell_face(object)
                        .is_some_and(|face| self.pack.face_has_variable_mana_cost(face))
                }) || self
                    .spell_ability(object)
                    .is_some_and(|ability| self.pack.ability_has_variable_additional_cost(ability))
            }
            super::in_flight::InFlightSubject::CastBack(object) => {
                self.card_definition(object).is_some_and(|definition| {
                    self.pack.cast_back_has_variable_mana_cost(definition)
                }) || self
                    .ability_for_subject(subject)
                    .is_some_and(|ability| self.pack.ability_has_variable_additional_cost(ability))
            }
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
                .is_some_and(|ability| {
                    self.pack.activation_has_variable_mana_cost(ability)
                        || ability.activation.as_ref().is_some_and(|activation| {
                            activation.loyalty_cost
                                == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX)
                        })
                        || self.pack.ability_has_variable_additional_cost(ability)
                        || ability.activation_time_source_counter_payment().is_some()
                }),
            _ => false,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_variable_decision(&self) -> Option<PendingVariableDecision> {
        let cursor = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::Variables { variables, .. } = &cursor.stage else {
            return None;
        };
        Some(PendingVariableDecision {
            id: cursor.decision,
            player: cursor.decision_player,
            authority: self.decision_authority(cursor.decision_player)?,
            spell: cursor.subject.object_opt()?,
            expected_revision: cursor.decision_revision,
            variables: variables.clone(),
        })
    }

    pub(super) fn suspend_for_variables(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        self.suspend_cast_subject_for_variables(
            meta,
            super::in_flight::InFlightSubject::Cast(object),
        )
    }

    pub(super) fn suspend_cast_subject_for_variables(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
    ) -> MagicOutcome {
        let variable = match self.payable_variable_range(meta.player, subject) {
            Ok(Some(value)) => value,
            Ok(None) => return rejected(CommandRejection::CannotPay),
            Err(error) => return faulted(error),
        };
        let variable =
            super::controlled_play::retry::initial_x_domain(self, meta.player, subject, &variable)
                .unwrap_or(variable);
        let variables =
            super::additional_cost::counted::with_beside_x(self, meta.player, subject, variable);
        let bestow_selected = super::bestow::selected(self, subject.object());
        let sneak_selected = super::sneak::selected(self, subject.object());
        let blitz_selected = super::blitz::selected(self, subject.object());
        let web_slinging_selected = super::web_slinging::selected(self, subject.object());
        let surge_selected = super::surge::selected(self, subject.object());
        let prowl_selected = super::prowl::selected(self, subject.object());
        let freerunning_selected = super::freerunning::selected(self, subject.object());
        let spectacle_selected = super::spectacle::selected(self, subject.object());
        let mut in_flight = match super::in_flight::InFlightAction::for_cast_variables(
            &self.state,
            meta,
            subject,
            variables.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let adventure_selected = self.chose_adventure_face(subject.object());
        let offered = super::flashback::variable_election(self, subject);
        if offered.is_some()
            || bestow_selected
            || adventure_selected
            || sneak_selected
            || blitz_selected
            || prowl_selected
            || freerunning_selected
            || spectacle_selected
            || surge_selected
            || web_slinging_selected
        {
            let mut choices = StackChoices {
                offered,
                blitzed: if blitz_selected {
                    crate::state::BlitzCost::Paid
                } else {
                    crate::state::BlitzCost::Unpaid
                },
                web_slinging: web_slinging_selected,
                surged: surge_selected.into(),
                freerunning: if freerunning_selected {
                    crate::state::FreerunningCost::Paid
                } else {
                    crate::state::FreerunningCost::Unpaid
                },
                prowl: if prowl_selected {
                    crate::state::ProwlCost::Paid
                } else {
                    crate::state::ProwlCost::Unpaid
                },
                spectacle: if spectacle_selected {
                    crate::state::SpectacleCost::Paid
                } else {
                    crate::state::SpectacleCost::Unpaid
                },
                sneak: sneak_selected.then_some(crate::state::SneakCostElection),
                ..Default::default()
            };
            if bestow_selected || adventure_selected {
                choices.modes.push(crate::state::ModeId(2));
            }
            if let Err(error) = in_flight.begin_variables(variables, choices) {
                return faulted(error);
            }
        }
        super::resolution_evaluation::retain_discover_cast(self, &mut in_flight);
        self.in_flight = Some(in_flight);
        let pending = self
            .pending_variable_decision()
            .expect("validated variable decision");
        MagicOutcome::SuspendedVariables(pending)
    }

    pub(super) fn suspend_activation_for_variables(
        &mut self,
        meta: MagicCommandMeta,
        activation: super::AbilityActivation,
    ) -> MagicOutcome {
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        let variable = match self.payable_variable_range(meta.player, subject) {
            Ok(Some(value)) => value,
            Ok(None) => return rejected(CommandRejection::CannotPay),
            Err(error) => return faulted(error),
        };
        let variables = vec![variable];
        let in_flight = match super::in_flight::InFlightAction::for_activation_variables(
            &self.state,
            meta,
            activation,
            variables.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.in_flight = Some(in_flight);
        let pending = self
            .pending_variable_decision()
            .expect("validated variable decision");
        MagicOutcome::SuspendedVariables(pending)
    }

    pub(super) fn suspend_resolution_for_variables(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
    ) -> MagicOutcome {
        if self.in_flight.is_some() {
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
        let variable = match self.payable_variable_range(decision_player, subject) {
            Ok(Some(value)) => value,
            Ok(None) => return rejected(CommandRejection::CannotPay),
            Err(error) => return faulted(error),
        };
        let variables = vec![variable];
        let in_flight = match super::in_flight::InFlightAction::for_resolution_variables(
            &self.state,
            meta,
            object,
            decision_player,
            variables.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.in_flight = Some(in_flight);
        let pending = self
            .pending_variable_decision()
            .expect("validated variable decision");
        MagicOutcome::SuspendedVariables(pending)
    }

    pub(super) fn suspend_resolution_for_effect_variable(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
        variable: PendingVariable,
    ) -> MagicOutcome {
        if self.in_flight.is_some() {
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let variables = vec![variable];
        let in_flight = match super::in_flight::InFlightAction::for_resolution_variables(
            &self.state,
            meta,
            object,
            decision_player,
            variables.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.in_flight = Some(in_flight);
        let pending = self
            .pending_variable_decision()
            .expect("validated variable decision");
        MagicOutcome::SuspendedVariables(pending)
    }

    pub(super) fn suspend_resolution_for_spell_effect_variable(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: PlayerId,
        variable: PendingVariable,
    ) -> MagicOutcome {
        if self.in_flight.is_some() {
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let variables = vec![variable];
        let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_variables(
            &self.state,
            meta,
            object,
            decision_player,
            variables.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.in_flight = Some(in_flight);
        let pending = self
            .pending_variable_decision()
            .expect("validated variable decision");
        MagicOutcome::SuspendedVariables(pending)
    }

    /// Puts the resolving spell's own chosen number in place, or answers the
    /// command when it cannot.
    ///
    /// A spell whose effect divides a number lets its controller choose that
    /// number as it resolves. An answered choice travels in the spell's own
    /// choices; an unanswered one suspends the resolution, and a choice with
    /// one legal answer is filled in rather than asked.
    pub(super) fn apply_resolution_number(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        spell: &mut crate::state::SpellState,
    ) -> Option<MagicOutcome> {
        let variable = match self.resolution_spell_number_variable(object, &spell.choices) {
            Ok(Some(value)) => value,
            Ok(None) => return None,
            Err(error) => return Some(faulted(error)),
        };
        match spell.choices.variables.get(&variable.id) {
            Some(value) if !variable.contains(*value) => {
                Some(faulted(EngineFault::InvalidInFlightVariables))
            }
            Some(_) => None,
            None if variable.minimum == variable.maximum => {
                spell
                    .choices
                    .variables
                    .insert(variable.id, variable.minimum);
                None
            }
            None => Some(self.suspend_resolution_for_spell_effect_variable(
                meta,
                object,
                spell.controller,
                variable,
            )),
        }
    }

    pub(super) fn resolution_spell_number_variable(
        &self,
        object: ObjectId,
        choices: &StackChoices,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        let Some(definition) = self.spell_ability(object) else {
            return Ok(None);
        };
        super::resolution_number::spell_choice(self, definition, choices)
    }

    pub(super) fn resolution_effect_variable(
        &self,
        object: ObjectId,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        let spell_choices = self.state.objects().get(object).and_then(|state| {
            let ObjectRole::Spell(spell) = &state.role else {
                return None;
            };
            Some(spell.choices.clone())
        });
        if let Some(spell_choices) = spell_choices {
            return self.resolution_spell_number_variable(object, &spell_choices);
        }
        if super::chosen_life_payment::is_payment(self.rules_query(), object) {
            return Ok(super::chosen_life_payment::choice(
                self.rules_query(),
                object,
            ));
        }
        if super::player_counter_payment::is_payment(self.rules_query(), object) {
            return Ok(super::player_counter_payment::choice(
                self.rules_query(),
                object,
            ));
        }
        let Some(ability) = self.rules_query().resolution_ability(object) else {
            return Ok(None);
        };
        if let Some(choice) = super::resolution_number::choice(self, &ability)? {
            return Ok(Some(choice));
        }
        let Some(program) = self.pack.catalog().program(ability.program) else {
            return Err(EngineFault::AbilityProgram);
        };
        if let Some(choice) = vizier_content_magic::decode_object_stored_integer(program)
            .map_err(|_| EngineFault::AbilityProgram)?
        {
            return Ok(Some(PendingVariable {
                allowed_values: Vec::new(),
                id: VariableId(0),
                minimum: CheckedI64::new(choice.minimum),
                maximum: CheckedI64::new(choice.maximum),
            }));
        }
        Ok(None)
    }

    pub(super) fn resolution_stored_integer_choice(
        &self,
        object: ObjectId,
    ) -> Result<Option<vizier_content_magic::StoredIntegerChoice>, EngineFault> {
        let Some(ability) = self.rules_query().resolution_ability(object) else {
            return Ok(None);
        };
        let Some(program) = self.pack.catalog().program(ability.program) else {
            return Err(EngineFault::AbilityProgram);
        };
        vizier_content_magic::decode_object_stored_integer(program)
            .map_err(|_| EngineFault::AbilityProgram)
    }

    pub(super) fn resume_variables(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let (decision_id, decision_revision, selections) = match &command {
            MagicCommand::ChooseVariables {
                decision_id,
                decision_revision,
                variables,
            } => (*decision_id, *decision_revision, Some(variables.as_slice())),
            MagicCommand::DecisionCancellation {
                decision_id,
                decision_revision,
            } => (*decision_id, *decision_revision, None),
            _ => return faulted(EngineFault::DecisionRouting),
        };
        let (key, _) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        let outcome = self.apply_variable_choice(meta, decision_id, decision_revision, selections);
        // A rejected answer must not poison a later legal answer with the same
        // payload (for example, one submitted by the actual deciding player).
        if matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ) {
            return outcome;
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    fn apply_variable_choice(
        &mut self,
        meta: MagicCommandMeta,
        decision_id: vizier_core::DecisionId,
        decision_revision: vizier_core::StateRevision,
        selections: Option<&[VariableSelection]>,
    ) -> MagicOutcome {
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        let super::in_flight::InFlightStage::Variables {
            variables,
            choices: prior_choices,
        } = &in_flight.stage
        else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
        {
            return rejected(CommandRejection::IllegalVariableDecision);
        }
        let subject = in_flight.subject;
        let decision_player = in_flight.decision_player;
        let Some(selections) = selections else {
            if super::resolution_evaluation::bidding::request(in_flight).is_some() {
                let cursor = in_flight.clone();
                return super::resolution_evaluation::bidding::answer(self, &cursor, None);
            }
            if let Some(outcome) = super::resolution_evaluation::exile_play::cancel_cast(self) {
                return outcome;
            }
            if let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject {
                if super::chosen_life_payment::is_payment(self.rules_query(), object)
                    && !super::chosen_life_payment::can_decline(self.rules_query(), object)
                {
                    return rejected(CommandRejection::IllegalVariableDecision);
                }
                if super::resolution_resource_payment::has_number_payment(
                    self.rules_query(),
                    object,
                ) || super::resolution_payment_stage::offers_any_amount(
                    self.rules_query(),
                    object,
                ) {
                    return self.decline_resolution_effect_variable(meta, object);
                }
                match self.resolution_stored_integer_choice(object) {
                    Ok(Some(choice)) if choice.optional => {
                        return self.decline_resolution_effect_variable(meta, object);
                    }
                    Ok(_) => {}
                    Err(error) => return faulted(error),
                }
            }
            return if matches!(
                subject,
                super::in_flight::InFlightSubject::ResolutionAbility(_)
                    | super::in_flight::InFlightSubject::ResolutionSpell(_)
            ) || super::controlled_play::is_instructed_cast(self, subject)
            {
                rejected(CommandRejection::IllegalVariableDecision)
            } else {
                self.in_flight = None;
                MagicOutcome::DecisionAborted
            };
        };
        let Some(variable_choices) = variable_choices(variables, selections) else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        if super::resolution_evaluation::bidding::request(in_flight).is_some() {
            let Some(amount) = variable_choices.variables.get(&VariableId(0)) else {
                return rejected(CommandRejection::IllegalVariableDecision);
            };
            let cursor = in_flight.clone();
            return super::resolution_evaluation::bidding::answer(
                self,
                &cursor,
                Some(amount.get()),
            );
        }
        let mut choices = prior_choices.clone();
        choices.variables.extend(variable_choices.variables);
        if !super::kicker_variable::record_repetitions(self, subject, &mut choices) {
            return rejected(CommandRejection::IllegalVariableDecision);
        }
        if super::kicker_variable::awaits(self, subject, prior_choices) {
            return super::kicker_variable::resume_payment(self, choices);
        }
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && super::suspend::is_suspend_action(self, activation)
        {
            let Some(value) = choices.variables.get(&VariableId(0)).copied() else {
                return rejected(CommandRejection::IllegalVariableDecision);
            };
            self.in_flight = None;
            return super::suspend::execute(self, meta, activation.source, Some(value));
        }
        if super::resolution_evaluation::bounded_draws::progress(in_flight).is_some() {
            let cursor = in_flight.clone();
            return super::resolution_evaluation::bounded_draws::choose(self, &cursor, &choices);
        }
        if super::resolution_evaluation::entry_integer_pending(self) {
            let cursor = in_flight.clone();
            let Some(value) = choices.variables.get(&VariableId(0)).copied() else {
                return rejected(CommandRejection::IllegalVariableDecision);
            };
            return super::resolution_evaluation::resume_entry_integer(self, &cursor, value);
        }
        if let super::in_flight::InFlightSubject::ResolutionSpell(object) = subject {
            match self.resolution_effect_variable(object) {
                Ok(Some(_)) => {
                    return self.finish_resolution_spell_effect_variable(meta, object, choices);
                }
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
            let Some(value) = choices.variables.get(&VariableId(0)).copied() else {
                return rejected(CommandRejection::IllegalVariableDecision);
            };
            if super::entry_life_payment::has_choice(self, object) {
                return super::entry_life_payment::finish(self, meta, object, value);
            }
            return super::entry_stored_integer::finish(self, meta, object, value);
        }
        if let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject {
            match self.resolution_effect_variable(object) {
                Ok(Some(_)) => {
                    return self.finish_resolution_effect_variable(meta, object, choices);
                }
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
        }
        if matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) {
            match self.bounded_cast_choice_allowed(decision_player, subject, &choices) {
                Ok(true) => {}
                Ok(false) => return rejected(CommandRejection::CastTimingRestriction),
                Err(error) => return faulted(error),
            }
        }
        let payable = self.subject_can_pay(decision_player, subject, &choices)
            || self.payable_for_reducing_targets(decision_player, subject, &choices);
        if !payable && !super::controlled_play::is_instructed_cast(self, subject) {
            return rejected(CommandRejection::CannotPay);
        }
        let groups = self.legal_target_groups_for_subject_with_choices(subject, &choices);
        if !payable
            && !super::controlled_play::retry::can_try_unpayable_x(
                self,
                decision_player,
                subject,
                &choices,
                &groups,
            )
        {
            return rejected(CommandRejection::CannotPay);
        }
        if !super::actions::target_groups_have_completion(&groups) {
            return rejected(CommandRejection::NoLegalTargets);
        }
        if groups.is_empty() {
            return if self.subject_cost_is_free(decision_player, subject, &choices)
                && !self.subject_requires_cost_choice(subject)
            {
                let transition = self
                    .in_flight
                    .as_mut()
                    .expect("variable transaction")
                    .begin_payment(choices.clone());
                // The transaction finishes under the identity that opened
                // it, as a payment choice does.
                let opened = self.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
                match transition {
                    Ok(()) => {
                        self.finish_paid_subject(opened, decision_player, subject, &choices, &[])
                    }
                    Err(error) => faulted(error),
                }
            } else {
                self.suspend_subject_for_payment(meta, subject, &choices)
            };
        }
        let transition = self
            .in_flight
            .as_mut()
            .expect("variable transaction")
            .begin_targets(groups.clone(), choices);
        match transition {
            Ok(()) => MagicOutcome::Suspended(PendingTargetDecision {
                id: self
                    .in_flight
                    .as_ref()
                    .expect("target transaction")
                    .decision,
                player: decision_player,
                authority: self
                    .decision_authority(decision_player)
                    .expect("validated decision subject"),
                spell: subject.object(),
                expected_revision: self
                    .in_flight
                    .as_ref()
                    .expect("target transaction")
                    .decision_revision,
                groups,
            }),
            Err(error) => faulted(error),
        }
    }

    pub(super) fn finish_resolution_spell_effect_variable(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
    ) -> MagicOutcome {
        let suspended = self.in_flight.take();
        if suspended.as_ref().is_none_or(|in_flight| {
            !in_flight.matches_resume_meta(meta)
                || in_flight.subject != super::in_flight::InFlightSubject::ResolutionSpell(object)
        }) {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        let Ok(Some(variable)) = self.resolution_effect_variable(object) else {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        };
        if choices.variables.len() != 1
            || choices
                .variables
                .get(&variable.id)
                .is_none_or(|value| !variable.contains(*value))
        {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        let Some(ObjectRole::Spell(spell)) =
            self.state.objects().get(object).map(|state| &state.role)
        else {
            self.in_flight = suspended;
            return faulted(EngineFault::StackObject);
        };
        let mut spell = spell.clone();
        spell.choices.variables.extend(choices.variables);
        let outcome = self.resolve_spell(meta, object, &spell);
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        outcome
    }

    pub(super) fn payable_x_range(
        &self,
        player: PlayerId,
        object: ObjectId,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        let subject = super::in_flight::InFlightSubject::Cast(object);
        self.payable_variable_range(player, subject)
    }

    pub(super) fn payable_variable_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        // Asked once to announce and again to suspend, and by every
        // projection of the offer: the answer holds while the state does.
        let key = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::hash::DefaultHasher::new();
            subject.hash(&mut hasher);
            if let Some(id) = super::flashback::variable_election(self, subject) {
                id.hash(&mut hasher);
            }
            subject
                .object_opt()
                .is_some_and(|object| super::blitz::selected(self, object))
                .hash(&mut hasher);
            subject
                .object_opt()
                .is_some_and(|object| {
                    super::prowl::selected(self, object)
                        || super::freerunning::selected(self, object)
                        || super::surge::selected(self, object)
                        || super::web_slinging::selected(self, object)
                })
                .hash(&mut hasher);
            // Each of these casts by another cost, so each asks another range.
            subject
                .object_opt()
                .map(|object| {
                    (
                        super::bestow::selected(self, object),
                        super::sneak::selected(self, object),
                    )
                })
                .hash(&mut hasher);
            subject
                .object_opt()
                .is_some_and(|object| super::spectacle::selected(self, object))
                .hash(&mut hasher);
            // A caster who chose to pay gives up the waiver, so X is paid.
            subject
                .object_opt()
                .is_some_and(|object| super::offered_cost::declined(self, object))
                .hash(&mut hasher);
            subject
                .object_opt()
                .and_then(|object| self.selected_spell_face(object))
                .hash(&mut hasher);
            if let Some(cost) =
                super::casting_form::selected_cost(self, subject, &StackChoices::default())
            {
                cost.index().hash(&mut hasher);
            }
            hasher.finish()
        };
        if let crate::state::Remembered::Known(range) =
            crate::state::variable_range(&self.state, player, key)
        {
            if crate::state::verifying_memos() {
                let fresh = self
                    .payable_variable_range_uncached(player, subject)?
                    .as_ref()
                    .map(memo_range);
                crate::state::check_memo("payable variable range", &range, &fresh);
            }
            return Ok(range.map(|(minimum, maximum, values)| PendingVariable {
                id: VariableId(0),
                minimum: CheckedI64::new(minimum),
                maximum: CheckedI64::new(maximum),
                allowed_values: values.into_iter().map(CheckedI64::new).collect(),
            }));
        }
        let range = self.payable_variable_range_uncached(player, subject)?;
        crate::state::remember_variable_range(
            &self.state,
            player,
            key,
            range.as_ref().map(memo_range),
        );
        Ok(range)
    }

    /// A variable the rules fix at one value: payable only at that value.
    fn fixed_variable_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        value: i64,
    ) -> Option<PendingVariable> {
        let choices = choices_for_x(value);
        self.subject_can_pay(player, subject, &choices)
            .then_some(PendingVariable::interval(
                VariableId(0),
                CheckedI64::new(value),
                CheckedI64::new(value),
            ))
    }

    fn payable_variable_range_uncached(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        if matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) && (super::delayed_free_cast::is_free_cast(self, subject.object())
            || super::airbend::can_cast(self, subject.object(), player)
            || (matches!(subject, super::in_flight::InFlightSubject::Cast(_))
                && super::flashback::variable_election(self, subject).is_none()
                && super::flashback::fixed_price(
                    self,
                    subject.object(),
                    player,
                    &StackChoices::default(),
                ))
            || super::play_grant::free(self, player, subject.object()))
            && self
                .selected_spell_face(subject.object())
                .is_some_and(|face| self.pack.face_has_variable_mana_cost(face))
        {
            let legal_zero = !self
                .ability_for_subject(subject)
                .is_some_and(graveyard_defined_x)
                || self
                    .opponent_graveyard_x_values(player)?
                    .contains(&CheckedI64::ZERO);
            return Ok(legal_zero
                .then(|| self.fixed_variable_range(player, subject, 0))
                .flatten());
        }
        // "Suspend X" is a special action, whose ability states no activation.
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && super::suspend::is_suspend_action(self, activation)
        {
            return Ok(super::suspend::variable_range(
                self,
                activation.source,
                player,
            ));
        }
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && let Some(ability) = self.effective_activated_ability_definition(
                activation.source,
                activation.ability_ordinal,
            )
            && let Some((counter, _)) = ability.activation_time_source_counter_payment()
        {
            let value = super::source_counter::target_count(
                self.rules_query(),
                &TargetRef::Object(activation.source),
                counter.runtime_tag(),
            )
            .ok_or(EngineFault::AbilityDefinition)?;
            return Ok(Some(PendingVariable {
                allowed_values: Vec::new(),
                id: VariableId(0),
                minimum: CheckedI64::ZERO,
                maximum: CheckedI64::new(value),
            }));
        }
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && let Some(ability) = self.effective_activated_ability_definition(
                activation.source,
                activation.ability_ordinal,
            )
            && let Some(counter) = ability
                .activation
                .as_ref()
                .and_then(|value| value.variable_mana_cost_counter)
        {
            let value = super::source_counter::target_count(
                self.rules_query(),
                &TargetRef::Object(activation.source),
                counter.runtime_tag(),
            )
            .ok_or(EngineFault::AbilityDefinition)?;
            return Ok(self.fixed_variable_range(player, subject, value));
        }
        if let Some(StatedRange(range)) = self.stated_variable_range(player, subject)? {
            return Ok(range);
        }
        if self
            .ability_for_subject(subject)
            .is_some_and(graveyard_defined_x)
        {
            let mut values = self.opponent_graveyard_x_values(player)?;
            values
                .retain(|value| self.subject_can_pay(player, subject, &choices_for_x(value.get())));
            return Ok(PendingVariable::from_sorted_values(VariableId(0), values));
        }
        if self
            .ability_for_subject(subject)
            .is_some_and(super::target_reassignment::spell_target_defines_x)
        {
            return Ok(self.spell_target_cost_range(player, subject));
        }
        if self.exact_mana_value_target(subject) {
            return self.exact_mana_value_target_range(player, subject);
        }
        let additional_cost_range = self.chosen_x_additional_cost_range(player, subject);
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && self
                .ability_for_subject(subject)
                .and_then(|ability| ability.activation.as_ref())
                .is_some_and(|definition| {
                    definition.loyalty_cost
                        == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX)
                })
        {
            let value = super::source_counter::target_count(
                self.rules_query(),
                &TargetRef::Object(activation.source),
                vizier_content_magic::CounterKind::Loyalty.runtime_tag(),
            )
            .and_then(|loyalty| {
                // Added counters pay a part of the chosen amount.
                loyalty.checked_add(super::loyalty_activation::counters_added(self, activation)?)
            })
            .ok_or(EngineFault::AbilityDefinition)?;
            return Ok(Some(PendingVariable {
                allowed_values: Vec::new(),
                id: VariableId(0),
                minimum: CheckedI64::ZERO,
                maximum: CheckedI64::new(value),
            }));
        }
        let minimum = minimum_x(self, subject).max(
            additional_cost_range
                .as_ref()
                .map_or(0, |range| range.minimum),
        );
        // A cost part bounds X by what it can take. Where the mana cost
        // prints X too, one number must satisfy both (rule 107.3i). Else
        // that part gives the maximum, and no mana source is read.
        let in_mana_cost = self.mana_cost_has_variable(subject);
        let mut maximum = if let Some(range) = &additional_cost_range
            && !in_mana_cost
        {
            range.maximum
        } else {
            self.mana_available_for_x(player, subject)?
        };
        let mut limit = i64::MAX;
        if let Some(range) = &additional_cost_range {
            limit = limit.min(range.maximum);
        }
        if let Some(target_maximum) =
            super::query_target_offers::chosen_target_maximum(self, subject)
        {
            limit = limit.min(target_maximum);
        }
        if let Some(variable_maximum) = self
            .ability_for_subject(subject)
            .and_then(|ability| ability.variable_maximum)
        {
            limit = limit.min(match variable_maximum {
                vizier_content_magic::VariableMaximum::ControlledSnowLands => {
                    self.rules_query().controlled_snow_land_count(player)?
                }
                vizier_content_magic::VariableMaximum::GreatestControlledToughness => {
                    super::keyword_action_blight::greatest_toughness(self, player)
                }
                vizier_content_magic::VariableMaximum::PlayersInGame => {
                    let players = self.rules_query().participating_players();
                    i64::try_from(players.len()).map_err(|_| EngineFault::AbilityDefinition)?
                }
            });
        }
        if let Some(discards) = super::additional_cost::discard_x::maximum(self, player, subject) {
            limit = limit.min(discards);
        }
        maximum = maximum.min(limit);
        // A value is payable when the cost can be paid for some targets that
        // the player may still choose (rules 601.2b, 601.2f).
        // A number beside X only reduces what is left to pay, so X is read
        // with the greatest one.
        let beside = super::additional_cost::counted::beside_x(self, player, subject);
        let payable = |value: i64| {
            let mut choices = choices_for_x(value);
            choices.offered = super::flashback::variable_election(self, subject);
            if let Some(beside) = &beside {
                choices.variables.insert(beside.id, beside.maximum);
            }
            self.subject_can_pay(player, subject, &choices)
                || self
                    .cost_reducing_targets(subject, &choices)
                    .is_some_and(|groups| {
                        let targeted = StackChoices {
                            target_groups: groups,
                            ..choices
                        };
                        self.subject_can_pay(player, subject, &targeted)
                    })
        };
        if in_mana_cost
            && additional_cost_range.is_none()
            && let Some(values) = self.values_across_reductions(subject, (minimum, maximum, limit))
        {
            return Ok(reduced::listed(values, &payable));
        }
        if in_mana_cost {
            maximum = self.maximum_x_after_cost_changes(subject, minimum, maximum, limit, &payable);
        }
        if maximum < minimum {
            return Ok(None);
        }
        if super::additional_cost::counted::reduces(self, subject) {
            return Ok(
                super::additional_cost::counted::payable_bounds(minimum, maximum, payable).map(
                    |(first, last)| {
                        PendingVariable::interval(
                            VariableId(0),
                            CheckedI64::new(first),
                            CheckedI64::new(last),
                        )
                    },
                ),
            );
        }
        if let Some(values) = additional_cost_range
            .as_ref()
            .and_then(|range| range.values.as_ref())
        {
            let listed = values
                .iter()
                .copied()
                .filter(|value| *value >= minimum && *value <= maximum && payable(*value));
            // Only a listed value states an object that the payer holds.
            return Ok(PendingVariable::from_sorted_values(
                VariableId(0),
                listed.map(CheckedI64::new).collect(),
            ));
        }
        if !payable(minimum) {
            return Ok(None);
        }
        let low = greatest_payable(minimum, maximum, &payable);
        Ok(Some(PendingVariable {
            allowed_values: Vec::new(),
            id: VariableId(0),
            minimum: CheckedI64::new(minimum),
            maximum: CheckedI64::new(low),
        }))
    }

    /// The one X that the text of an activation states (rule 107.3c), when
    /// it states one.
    fn stated_variable_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<Option<StatedRange>, EngineFault> {
        let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
            return Ok(None);
        };
        let Some(stated) = self
            .ability_for_subject(subject)
            .and_then(|ability| ability.activation.as_ref())
            .and_then(|definition| definition.variable_mana_cost_value)
        else {
            return Ok(None);
        };
        let source = crate::state::ObjectReference::Live(activation.source);
        // "The mana value of the exiled card" is no number when there is no
        // such card, so X cannot be paid. A sum over no card would be zero
        // (rule 107.2).
        if stated.of_exiled_card
            && super::evaluator::RuntimeQueries::cards_exiled_with(&self.rules_query(), &source)
                .is_none_or(|cards| cards.is_empty())
        {
            return Ok(Some(StatedRange(None)));
        }
        let value = super::condition_program::count(
            self.rules_query(),
            stated.value.program,
            stated.value.register,
            &source,
            player,
        )?;
        let range = self.fixed_variable_range(player, subject, value);
        Ok(Some(StatedRange(range)))
    }

    /// The values of X that the text defines as the cost of a target spell.
    fn spell_target_cost_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<PendingVariable> {
        let query = self.rules_query();
        let mut values = self
            .legal_target_groups_for_subject_with_variables(subject, None)
            .into_iter()
            .flat_map(|group| group.legal_targets)
            .filter_map(|target| {
                super::target_reassignment::spell_target_cost(
                    query,
                    &super::actions::target_reference(target),
                )
            })
            .collect::<Vec<_>>();
        values.sort_unstable();
        values.dedup();
        values.retain(|value| self.subject_can_pay(player, subject, &choices_for_x(value.get())));
        PendingVariable::from_sorted_values(VariableId(0), values)
    }

    /// This finite domain is sound only for one mandatory permanent target
    /// whose predicate conjunctively requires its mana value to equal X.
    pub(super) fn exact_mana_value_target(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        use vizier_content_magic::{
            NumberExpr, NumberVariable, TargetChooser, TargetComparison, TargetNumericComparison,
            TargetNumericValue, TargetObjectRole, TargetPredicate,
        };
        let Some(ability) = self.ability_for_subject(subject) else {
            return false;
        };
        if ability.mode_choice.is_some()
            || !ability.additional_costs.is_empty()
            || ability.variable_maximum.is_some()
            || !self.mana_cost_has_variable(subject)
        {
            return false;
        }
        let [target] = ability.targets.as_slice() else {
            return false;
        };
        if target.minimum != 1
            || target.maximum != 1
            || target.chooser != TargetChooser::AbilityController
        {
            return false;
        }
        target.maximum_source_counter.is_none()
            && matches!(
                &target.predicate,
                TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
                    role: TargetObjectRole::Permanent,
                    value: TargetNumericValue::ManaValue,
                    comparison: TargetComparison::Equal,
                    operand: NumberExpr::Variable(NumberVariable::ChosenX),
                    ..
                })
            )
    }

    /// Enumerate public candidates and recheck both legality and actual
    /// payment at each candidate's value; gaps are not interpolated.
    fn exact_mana_value_target_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        use super::evaluator::RuntimeQueries as _;
        let groups = self.legal_target_groups_for_subject_with_variables(subject, None);
        let [group] = groups.as_slice() else {
            return Ok(None);
        };
        if group.minimum != 1
            || group.maximum != 1
            || !group.candidate_partitions.is_empty()
            || !group.relations.is_empty()
        {
            return Ok(None);
        }
        let query = self.rules_query();
        let mut values = Vec::new();
        for target in &group.legal_targets {
            let super::Target::Object(object) = target else {
                return Ok(None);
            };
            let Some(value) =
                query.object_mana_value(&crate::state::ObjectReference::Live(*object))
            else {
                return Ok(None);
            };
            if value >= minimum_x(self, subject) {
                values.push(value);
            }
        }
        values.sort_unstable();
        values.dedup();
        let mut payable = Vec::new();
        for value in values {
            let mut choices = choices_for_x(value);
            choices.offered = super::flashback::variable_election(self, subject);
            let groups = self.legal_target_groups_for_subject_with_choices(subject, &choices);
            let [group] = groups.as_slice() else {
                return Ok(None);
            };
            if group.minimum != 1
                || group.maximum != 1
                || !group.candidate_partitions.is_empty()
                || !group.relations.is_empty()
            {
                return Ok(None);
            }
            // The mandatory target must satisfy the selection rule and
            // the cost at once. A discount on a different target cannot
            // pay for the required one.
            for target in &group.legal_targets {
                let targeted = StackChoices {
                    target_groups: vec![TargetGroup {
                        occurrence: TargetOccurrenceId(u64::from(group.id)),
                        restriction: TargetSpecId(group.id),
                        targets: vec![super::resolve_targets::target_ref(*target)],
                    }],
                    ..choices.clone()
                };
                if self.flagbearer_target_selection_is_legal(
                    subject, player, player, &groups, &targeted,
                )? && self.subject_can_pay(player, subject, &targeted)
                {
                    payable.push(CheckedI64::new(value));
                    break;
                }
            }
        }
        // A contiguous range needs no list on the wire. Never widen
        // a sparse domain by discarding the list of permitted choices.
        if payable.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            && let [first, .., last] = payable.as_slice()
            && last.get().checked_sub(first.get()) == i64::try_from(payable.len() - 1).ok()
        {
            return Ok(Some(PendingVariable::interval(
                VariableId(0),
                *first,
                *last,
            )));
        }
        Ok(PendingVariable::from_sorted_values(VariableId(0), payable))
    }

    /// The greatest amount that the player can put into an X of a mana cost.
    pub(super) fn mana_available_for_x(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<i64, EngineFault> {
        let unlimited = self.unlimited_mana_for(player);
        let available = if unlimited.every_kind {
            i64::MAX
        } else if unlimited.kinds.is_empty() {
            self.maximum_available_mana(player, subject)?
        } else {
            // Any amount of the assumed kinds can be produced; the values
            // worth reading stop where nothing on the board could use more.
            self.maximum_available_mana(player, subject)?
                .saturating_add(self.assumed_mana_horizon())
        };
        Ok(
            available.saturating_add(super::payment::assist::additional_capacity(
                self, player, subject,
            )?),
        )
    }

    /// The values of an X in a mana cost that `choices` elect, such as the
    /// one of "Kicker {X}".
    pub(super) fn elected_x_range(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Result<Option<PendingVariable>, EngineFault> {
        let payable = |value: i64| {
            let mut with_x = choices.clone();
            with_x
                .variables
                .insert(VariableId(0), CheckedI64::new(value));
            self.subject_can_pay(player, subject, &with_x)
        };
        if !payable(0) {
            return Ok(None);
        }
        let available = self.mana_available_for_x(player, subject)?;
        let maximum = self.maximum_x_after_cost_changes(subject, 0, available, i64::MAX, &payable);
        Ok(Some(PendingVariable::interval(
            VariableId(0),
            CheckedI64::ZERO,
            CheckedI64::new(greatest_payable(0, maximum, &payable)),
        )))
    }

    /// The mana that the board produces does not bound X: the total cost is
    /// what is left after increases and reductions (rule 601.2f), and a
    /// reduction can pay for a part of X. Payment also has ways that are not
    /// mana (convoke, delve, improvise). So where the whole of `maximum` is
    /// payable, look further until a value is not. Each step doubles, so the
    /// work is at most twice the binary logarithm of the answer in payment
    /// checks. A cost that does not grow with X is not searched.
    fn maximum_x_after_cost_changes(
        &self,
        subject: super::in_flight::InFlightSubject,
        minimum: i64,
        maximum: i64,
        limit: i64,
        payable: &dyn Fn(i64) -> bool,
    ) -> i64 {
        let mut reached = maximum.max(minimum);
        if reached >= limit || !self.mana_demand_grows_with_x(subject) || !payable(reached) {
            return maximum;
        }
        let mut step = 1_i64;
        while reached < limit {
            let next = reached.saturating_add(step).min(limit);
            if !payable(next) {
                // `reached` is payable and `next` is not.
                return next - 1;
            }
            reached = next;
            step = step.saturating_mul(2);
        }
        reached
    }

    /// Whether targets that are still to choose can reduce the cost to one
    /// that the player pays (rules 601.2b, 601.2f).
    fn payable_for_reducing_targets(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        choices.target_groups.is_empty()
            && self
                .cost_reducing_targets(subject, choices)
                .is_some_and(|groups| {
                    let targeted = StackChoices {
                        target_groups: groups,
                        ..choices.clone()
                    };
                    self.subject_can_pay(player, subject, &targeted)
                })
    }

    /// Targets under which a reduction by targets applies (rule 601.2f): in
    /// each target group the legal target that leaves the least mana to pay.
    /// `None` where no legal target changes the price. One price is read for
    /// each legal target.
    pub(super) fn cost_reducing_targets(
        &self,
        subject: super::in_flight::InFlightSubject,
        base: &StackChoices,
    ) -> Option<Vec<TargetGroup>> {
        let groups = self.legal_target_groups_for_subject_with_choices(subject, base);
        if !self.has_legal_targeted_cost_reduction(subject, &groups) {
            return None;
        }
        let chosen = groups.iter().filter_map(|group| {
            let single = |target: &super::Target| TargetGroup {
                occurrence: TargetOccurrenceId(u64::from(group.id)),
                restriction: TargetSpecId(group.id),
                targets: vec![super::resolve_targets::target_ref(*target)],
            };
            group
                .legal_targets
                .iter()
                .filter(|_| group.maximum > 0)
                .map(single)
                .min_by_key(|candidate| {
                    let targeted = StackChoices {
                        target_groups: vec![candidate.clone()],
                        ..base.clone()
                    };
                    self.requirements_options_with_static_modifiers(subject, &targeted)
                        .into_iter()
                        .flatten()
                        .map(|(requirements, _)| {
                            requirements.iter().fold(0_i64, |total, requirement| {
                                total.saturating_add(required_mana(requirement))
                            })
                        })
                        .min()
                        .unwrap_or(i64::MAX)
                })
        });
        Some(chosen.collect())
    }

    /// Whether the total mana cost has no fixed size: X larger than every
    /// reduction makes it larger.
    fn mana_demand_grows_with_x(&self, subject: super::in_flight::InFlightSubject) -> bool {
        const BEYOND_REDUCTIONS: i64 = 1 << 30;
        let demand = |value| self.mana_demand_at(subject, value);
        matches!(
            (demand(0), demand(BEYOND_REDUCTIONS)),
            (Some(none), Some(large)) if large > none
        )
    }

    /// Whether the selected mana cost of the subject prints X.
    fn mana_cost_has_variable(&self, subject: super::in_flight::InFlightSubject) -> bool {
        use super::in_flight::InFlightSubject as Subject;
        if let Some(variable) = super::casting_form::variable_cost(self, subject) {
            return variable;
        }
        match subject {
            // The flashback cost that counts X has no {X} of its own.
            Subject::Cast(_) if self.flashback_x_parts(subject).is_some() => false,
            Subject::Cast(object) if super::surge::selected(self, object) => {
                super::surge::mana_variable(self, object)
            }
            Subject::Cast(object) => {
                // A madness cost can grow past the available mana when
                // reductions apply, even if the printed cost has no X.
                if self.pack.has_madness()
                    && let Some(cost) = self
                        .owner(object)
                        .and_then(|owner| super::madness::cost_id(self, object, owner))
                {
                    return self.pack.cost_contains_x(cost);
                }
                self.selected_spell_face(object)
                    .is_some_and(|face| self.pack.face_has_variable_mana_cost(face))
            }
            Subject::CastBack(object) => self
                .card_definition(object)
                .is_some_and(|definition| self.pack.cast_back_has_variable_mana_cost(definition)),
            Subject::ActivatedAbility(activation) => self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
                .is_some_and(|ability| self.pack.activation_has_variable_mana_cost(ability)),
            Subject::PlayLand(_)
            | Subject::ResolutionAbility(_)
            | Subject::ResolutionSpell(_)
            | Subject::SpecialAction(_)
            | Subject::TurnUntap(_)
            | Subject::CombatDamage
            | Subject::CombatDamageAssignment
            | Subject::CombatDeclaration
            | Subject::ReturnEntry(_)
            | Subject::TurnBoundary
            | Subject::TriggerPlacement(_)
            | Subject::OpeningHand => false,
        }
    }

    /// How much mana beyond what the board produces a variable could still
    /// use, under an assumption of unbounded mana: every player's life and
    /// every creature's toughness, which bound what damage or counters can
    /// change, plus a margin. The assumption itself already leaves the
    /// enumeration incomplete, so this bounds it without deciding anything.
    pub(super) fn assumed_mana_horizon(&self) -> i64 {
        use crate::state::{ObjectRole, ZoneKind};
        let query = self.rules_query();
        let mut horizon = 8_i64;
        for player in &query.active_game().player_ring {
            if let Some(state) = query.player(*player) {
                horizon += state.life.get().clamp(0, 100);
            }
        }
        let mut characteristics = self.characteristic_query();
        for object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
            let Some(state) = query.object(*object) else {
                continue;
            };
            if !matches!(state.role, ObjectRole::Permanent(_)) {
                continue;
            }
            if let Ok(current) = characteristics.derive_shared(*object) {
                horizon += current.toughness.map_or(0, CheckedI64::get).clamp(0, 100);
            }
        }
        horizon.min(200)
    }

    pub(in crate::game) fn maximum_available_mana(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
    ) -> Result<i64, EngineFault> {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_available_mana_maximum();
        let mut maximum = self
            .player(player)
            .ok_or(EngineFault::VariableRangeOverflow)?
            .mana
            .iter()
            .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))
            .ok_or(EngineFault::VariableRangeOverflow)?;
        let mut source_maxima = BTreeMap::<ObjectId, i64>::new();
        for activation in self.available_mana_abilities_for_subject(player, subject) {
            let Some(amount) = self.mana_units_for(player, activation).and_then(|units| {
                units
                    .iter()
                    .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))
            }) else {
                continue;
            };
            source_maxima
                .entry(activation.source)
                .and_modify(|value| *value = (*value).max(amount))
                .or_insert(amount);
        }
        for amount in source_maxima.into_values() {
            maximum = maximum
                .checked_add(amount)
                .ok_or(EngineFault::VariableRangeOverflow)?;
        }
        Ok(maximum)
    }
}

fn variable_choices(
    expected: &[PendingVariable],
    selections: &[VariableSelection],
) -> Option<StackChoices> {
    if expected.len() != selections.len() {
        return None;
    }
    let mut variables = BTreeMap::new();
    for selection in selections {
        let descriptor = expected
            .iter()
            .find(|variable| variable.id == selection.variable)?;
        if !descriptor.contains(selection.value)
            || variables
                .insert(selection.variable, selection.value)
                .is_some()
        {
            return None;
        }
    }
    Some(StackChoices {
        variables,
        ..StackChoices::default()
    })
}

fn required_mana(requirement: &crate::state::ManaRequirement) -> i64 {
    use crate::state::ManaRequirement as Need;
    match requirement {
        Need::Generic(amount)
        | Need::Colored(_, amount)
        | Need::Hybrid(_, _, amount)
        | Need::Colorless(amount)
        | Need::Snow(amount) => amount.get(),
    }
}

/// The greatest payable value from `minimum` to `maximum`. `minimum` is
/// payable, and payment only gets harder as X grows.
pub(super) fn greatest_payable(minimum: i64, maximum: i64, payable: &dyn Fn(i64) -> bool) -> i64 {
    let mut low = minimum;
    let mut high = maximum;
    while low < high {
        let distance = high - low;
        let middle = low + distance / 2 + distance % 2;
        if payable(middle) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

fn choices_for_x(value: i64) -> StackChoices {
    StackChoices {
        variables: BTreeMap::from([(VariableId(0), CheckedI64::new(value))]),
        ..StackChoices::default()
    }
}

fn memo_range(range: &PendingVariable) -> (i64, i64, Vec<i64>) {
    (
        range.minimum.get(),
        range.maximum.get(),
        range
            .allowed_values
            .iter()
            .map(|value| value.get())
            .collect(),
    )
}
