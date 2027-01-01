use vizier_core::{DecisionId, ObjectId, StateRevision};

use super::command::{faulted, rejected};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingModeDecision, PendingTargetDecision,
};
use crate::state::{ModeId, StackChoices};

#[path = "mode_resolution.rs"]
pub(super) mod resolution;

impl PendingModeDecision {
    /// Answer an optional mode decision by selecting no modes.
    ///
    /// This is a choice, not cancellation. Returns `None` unless the issued
    /// decision permits an empty selection; it does not grant admission to any
    /// particular zero-minimum modal ability.
    #[must_use]
    pub fn choose_none(&self) -> Option<MagicCommand> {
        self.choose_modes(Vec::new())
    }

    #[must_use]
    pub fn choose_modes(&self, modes: Vec<ModeId>) -> Option<MagicCommand> {
        vizier_engine::mode_selection::SelectionPolicy {
            minimum: self.minimum,
            maximum: self.maximum,
            allow_repetition: self.allow_repetition,
        }
        .accepts(&self.modes, &modes)
        .then_some(())
        .filter(|()| {
            self.budget
                .as_ref()
                .is_none_or(|budget| budget.accepts(&self.modes, &modes))
        })
        .map(|()| MagicCommand::ChooseModes {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            modes,
        })
    }
}

impl MagicEngine {
    pub(in crate::game) fn mode_subject_allows_repetition(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        self.ability_for_subject(subject)
            .and_then(|ability| ability.mode_choice.as_ref())
            .is_some_and(|choice| choice.allow_repetition)
    }

    /// The budget of the modes of `subject`, with a weight for each of
    /// `offered`.
    pub(in crate::game) fn mode_subject_budget(
        &self,
        subject: super::in_flight::InFlightSubject,
        offered: &[ModeId],
    ) -> Option<vizier_engine::mode_selection::WeightBudget> {
        self.ability_for_subject(subject)
            .and_then(|ability| ability.mode_choice.as_ref())
            .and_then(|choice| super::decision_modes::budget(choice, offered))
    }

    pub(super) fn mode_decision_cancelable(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        !self.in_flight.as_ref().is_some_and(|cursor| {
            cursor
                .mana_ability
                .as_deref()
                .is_some_and(|ability| ability.next_mana_trigger.is_some())
        }) && !self
            .in_flight
            .as_ref()
            .is_some_and(super::mode_chooser::handed)
            && !matches!(
                subject,
                super::in_flight::InFlightSubject::ResolutionSpell(_)
                    | super::in_flight::InFlightSubject::ResolutionAbility(_)
            )
            && !super::controlled_play::is_instructed_cast(self, subject)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_mode_decision(&self) -> Option<PendingModeDecision> {
        if super::entry_values::is_pending(self) {
            return match self.pending_entry_value_decision()? {
                MagicOutcome::SuspendedModes(pending) => Some(pending),
                _ => None,
            };
        }
        let in_flight = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::Modes {
            minimum,
            maximum,
            modes,
            ..
        } = &in_flight.stage
        else {
            return None;
        };
        Some(PendingModeDecision {
            allow_repetition: self.mode_subject_allows_repetition(in_flight.subject),
            budget: self.mode_subject_budget(in_flight.subject, modes),
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            spell: in_flight.subject.object(),
            expected_revision: in_flight.decision_revision,
            minimum: *minimum,
            maximum: *maximum,
            modes: modes.clone(),
        })
    }

    pub(super) fn suspend_for_modes(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        self.suspend_subject_for_modes(meta, super::in_flight::InFlightSubject::Cast(object))
    }

    pub(super) fn suspend_subject_for_modes(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
    ) -> MagicOutcome {
        if !super::mode_chooser::by_opponent(self, subject) {
            return self.suspend_modes_chosen_by(meta, subject, None);
        }
        match super::mode_chooser::candidates(self, meta.player).as_slice() {
            &[opponent] => self.suspend_modes_chosen_by(meta, subject, Some(opponent)),
            _ => super::mode_chooser::elect(self, meta, subject),
        }
    }

    /// Suspend for the modes. `chooser` is the other player who chooses them
    /// as the spell is cast.
    pub(super) fn suspend_modes_chosen_by(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        chooser: Option<vizier_core::PlayerId>,
    ) -> MagicOutcome {
        let modes = match self.ability_for_subject(subject) {
            Some(ability) => self.offered_modes(subject, ability),
            None => return faulted(EngineFault::AbilityDefinition),
        };
        let decision_player = match subject {
            super::in_flight::InFlightSubject::ResolutionAbility(object)
            | super::in_flight::InFlightSubject::ResolutionSpell(object) => self
                .controller(object)
                .ok_or(EngineFault::AbilityDefinition),
            _ => Ok(chooser.unwrap_or(meta.player)),
        };
        let decision_player = match decision_player {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        // A condition on the mode count reads the player who chooses.
        let Some((minimum, maximum)) = self
            .ability_for_subject(subject)
            .and_then(|ability| ability.mode_choice.as_ref())
            .map(|choice| self.offered_mode_bounds(choice, subject, decision_player, modes.len()))
        else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let in_flight_result = super::in_flight::InFlightAction::for_subject_modes_with_player(
            &self.state,
            meta,
            subject,
            decision_player,
            minimum,
            maximum,
            modes.clone(),
        );
        let mut in_flight = match in_flight_result {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        super::collect_evidence_cast::retain_choices(self, &mut in_flight);
        super::resolution_evaluation::retain_discover_cast(self, &mut in_flight);
        if chooser.is_some() {
            in_flight.cast_choices.set_mode_chooser(chooser);
            in_flight.refresh_hash();
        }
        if let Some(previous) = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.subject == subject)
        {
            let Some(revision) = previous.decision_revision.0.checked_add(1) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            in_flight.decision_revision = StateRevision(revision);
            in_flight.refresh_hash();
        }
        let decision = in_flight.decision;
        let decision_revision = in_flight.decision_revision;
        self.in_flight = Some(in_flight);
        let pending = PendingModeDecision {
            allow_repetition: self.mode_subject_allows_repetition(subject),
            budget: self.mode_subject_budget(subject, &modes),
            id: decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            spell: subject.object(),
            expected_revision: decision_revision,
            minimum,
            maximum,
            modes,
        };
        MagicOutcome::SuspendedModes(pending)
    }

    pub(super) fn resume_modes(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let (decision_id, decision_revision, selections) = match &command {
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
                ..
            } => (*decision_id, *decision_revision, Some(modes.as_slice())),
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
        let outcome = self.apply_mode_choice(meta, decision_id, decision_revision, selections);
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    /// Resume the shared cast transaction with its elected cost or face.
    pub(super) fn resume_cast_choices(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
    ) -> MagicOutcome {
        let original = self.in_flight.clone();
        let transition = self
            .in_flight
            .as_mut()
            .expect("cast choice transaction")
            .begin_payment(choices.clone());
        if let Err(error) = transition {
            return faulted(error);
        }
        let outcome = self.begin_cast_with_face_choice(meta, object, choices);
        if matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ) {
            self.in_flight = original;
        }
        outcome
    }

    pub(super) fn apply_mode_choice(
        &mut self,
        meta: MagicCommandMeta,
        decision_id: DecisionId,
        decision_revision: StateRevision,
        selections: Option<&[ModeId]>,
    ) -> MagicOutcome {
        use super::resolution_evaluation::exile_play::faces;

        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalModeDecision);
        };
        let super::in_flight::InFlightStage::Modes {
            minimum,
            maximum,
            modes,
            gift,
        } = &in_flight.stage
        else {
            return rejected(CommandRejection::IllegalModeDecision);
        };
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
        {
            return rejected(CommandRejection::IllegalModeDecision);
        }
        let subject = in_flight.subject;
        let gift = *gift;
        if super::mode_chooser::handed(in_flight) {
            // The other player cannot take the cast back.
            return match selections {
                Some(selections) => {
                    super::mode_chooser::take_back(self, decision_id, decision_revision, selections)
                }
                None => rejected(CommandRejection::IllegalModeDecision),
            };
        }
        let Some(selections) = selections else {
            if !self.mode_decision_cancelable(subject) {
                return rejected(CommandRejection::IllegalModeDecision);
            }
            if let Some(outcome) = super::resolution_evaluation::exile_play::cancel_cast(self) {
                return outcome;
            }
            self.in_flight = None;
            return MagicOutcome::DecisionAborted;
        };
        if !(vizier_engine::mode_selection::SelectionPolicy {
            minimum: *minimum,
            maximum: *maximum,
            allow_repetition: self.mode_subject_allows_repetition(subject),
        })
        .accepts(modes, selections)
            || self
                .mode_subject_budget(subject, modes)
                .is_some_and(|budget| !budget.accepts(modes, selections))
        {
            return rejected(CommandRejection::IllegalModeDecision);
        }
        if in_flight
            .mana_ability
            .as_deref()
            .is_some_and(|ability| ability.next_mana_trigger.is_some())
        {
            return self.resume_mana_trigger(meta, selections[0]);
        }
        if super::offered_cost::is_election(modes) {
            return super::offered_cost::resume(self, meta, subject, selections);
        }
        if super::controlled_play::land::face_context(
            self,
            subject,
            in_flight.decision_player,
            modes,
        )
        .is_some()
        {
            return super::controlled_play::land::finish_face(self, selections)
                .expect("validated controlled land face choice");
        }
        if faces::context(self, subject, in_flight.decision_player, modes).is_some() {
            return faces::finish(self, selections).expect("validated exile-play face choice");
        }
        if super::cascade::expected_face_modes(self, in_flight).is_some() {
            return super::cascade::finish_face(self, meta, selections)
                .expect("cascade face choice");
        }
        let modes = modes.clone();
        if let Some(outcome) = self.choose_cast_cost(meta, subject, &modes, selections) {
            return outcome;
        }
        if matches!(subject, super::in_flight::InFlightSubject::Cast(_))
            && super::mutate::definition(self.rules_query(), subject.object()).is_some()
        {
            return super::mutate::cast_mode(self, meta, subject, selections)
                .unwrap_or_else(|| faulted(EngineFault::DecisionRouting));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && ((modes.as_slice() == [ModeId(1), ModeId(2)]
                && super::bestow::cost_id(self, object).is_some())
                || ((super::adventure_layout::is_hand_cast_choice(self, object, meta.player)
                    || super::adventure_layout::is_granted_adventure(self, object, meta.player))
                    && self.in_flight.as_ref().is_some_and(|cursor| {
                        modes
                            == super::adventure_layout::face_modes(
                                self,
                                meta.player,
                                object,
                                &cursor.cast_choices,
                            )
                    })))
        {
            let mut choices = self.in_flight.as_ref().map_or_else(
                || super::gift::choices(gift),
                |cursor| cursor.cast_choices.clone(),
            );
            choices.gift = gift;
            choices.modes.extend_from_slice(selections);
            return self.resume_cast_choices(meta, object, choices);
        }
        if let Some(outcome) = resolution::choose(self, meta, subject, selections) {
            return outcome;
        }
        let object = subject.object();
        let mut choices = self.in_flight.as_ref().map_or_else(
            || super::gift::choices(gift),
            |cursor| cursor.cast_choices.clone(),
        );
        choices.gift = gift;
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && let Err(code) =
                super::adventure_layout::timing_allows(self, object, meta.player, selections)
        {
            return rejected(code);
        }
        let split_selected = if let super::in_flight::InFlightSubject::Cast(object) = subject {
            match self.select_split_half_for_mode(object, meta.player, selections) {
                Ok(value) => value,
                Err(code) => return rejected(code),
            }
        } else {
            false
        };
        super::fuse::lock_bodies(self, object, split_selected, &mut choices);
        if !split_selected {
            if !super::decision_modes::valid_choice(
                self.ability_for_subject(subject)
                    .and_then(|ability| ability.mode_choice.as_ref())
                    .map(|v| &**v),
                selections,
            ) {
                return rejected(CommandRejection::IllegalModeDecision);
            }
            choices.modes = super::decision_modes::printed_order(selections);
            super::casting_branch::record_choice(self, subject, &mut choices);
            if (super::casting_branch::has_cost(self, subject) || choices.times_kicked > 0)
                && !self.additional_costs_have_completion(meta.player, subject, &choices)
            {
                return rejected(CommandRejection::CannotPay);
            }
            if selections.is_empty() {
                if !self.allows_empty_modes(subject, object) {
                    return rejected(CommandRejection::IllegalModeDecision);
                }
                choices.empty_modes_selected = true;
            }
        }

        if super::casting_form::selected_cost(self, subject, &choices).is_some()
            && (!super::casting_form::available(self, subject)
                || super::offered_cost::cost_of(&self.pack, &choices).is_some())
        {
            return rejected(CommandRejection::IllegalModeDecision);
        }
        if choices.collect_evidence().is_none()
            && super::casting_form::selected_variable_cost(self, subject, &choices)
                .unwrap_or_else(|| self.mode_subject_has_variable_cost(subject))
        {
            return super::mode_variables::suspend(self, meta, subject, choices);
        }

        self.continue_with_choices(meta, subject, choices)
    }

    /// Go on with an announcement after a choice of this decision: ask its
    /// targets, or finish it without them.
    pub(super) fn continue_with_choices(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choices: crate::state::StackChoices,
    ) -> MagicOutcome {
        let object = subject.object();
        let groups = if choices.empty_modes_selected {
            Vec::new()
        } else {
            self.legal_target_groups_for_subject_with_choices(subject, &choices)
        };
        if !super::actions::target_groups_have_completion(&groups) {
            return rejected(CommandRejection::NoLegalTargets);
        }
        if groups.is_empty() {
            return self.finish_mode_choice_without_targets(meta, (subject, object), choices);
        }
        let transition = self
            .in_flight
            .as_mut()
            .expect("mode transaction")
            .begin_targets(groups.clone(), choices);
        match transition {
            Ok(()) => {
                let current = self.in_flight.as_ref().expect("target transaction");
                MagicOutcome::Suspended(PendingTargetDecision {
                    id: current.decision,
                    player: meta.player,
                    authority: self
                        .decision_authority(meta.player)
                        .expect("validated decision subject"),
                    spell: object,
                    expected_revision: current.decision_revision,
                    groups,
                })
            }
            Err(error) => faulted(error),
        }
    }

    /// Finish a mode choice that asks no target: record the modes on the stack
    /// object, or go on to the payment.
    fn finish_mode_choice_without_targets(
        &mut self,
        meta: MagicCommandMeta,
        (subject, object): (super::in_flight::InFlightSubject, ObjectId),
        choices: crate::state::StackChoices,
    ) -> MagicOutcome {
        if matches!(
            subject,
            super::in_flight::InFlightSubject::ResolutionAbility(_)
        ) {
            let Some((before, source)) =
                self.state
                    .objects()
                    .get(object)
                    .and_then(|value| match &value.role {
                        crate::state::ObjectRole::StackAbility(ability) => {
                            Some((ability.choices.clone(), ability.source.clone()))
                        }
                        _ => None,
                    })
            else {
                return faulted(EngineFault::StackObject);
            };
            let record = self.ability_for_subject(subject).and_then(|ability| {
                super::modes_chosen::record(
                    self.rules_query(),
                    ability,
                    &source,
                    &choices.modes,
                    &[],
                )
            });
            let suspended = self.in_flight.take();
            let mut events = vec![crate::state::MagicEventKind::StackChoicesChanged {
                object,
                before: Box::new(before),
                after: Box::new(choices),
            }];
            events.extend(record);
            let outcome = self.commit(meta, crate::state::RulesSource::Object(source), events);
            if !outcome.accepted_boundary() {
                self.in_flight = suspended;
            }
            return outcome;
        }
        if self.subject_cost_is_free(meta.player, subject, &choices)
            && !self.subject_requires_cost_choice(subject)
        {
            self.finish_paid_subject(meta, meta.player, subject, &choices, &[])
        } else {
            self.suspend_subject_for_payment(meta, subject, &choices)
        }
    }

    /// A spell or a trigger that allows a choice of no mode (rule 700.2).
    fn allows_empty_modes(
        &self,
        subject: super::in_flight::InFlightSubject,
        object: ObjectId,
    ) -> bool {
        (matches!(subject, super::in_flight::InFlightSubject::Cast(_))
            || matches!(
                subject,
                super::in_flight::InFlightSubject::ResolutionAbility(_)
            ) && self.state.objects().get(object).is_some_and(|state| {
                matches!(
                    &state.role,
                    crate::state::ObjectRole::StackAbility(ability)
                        if matches!(ability.kind,
                            crate::state::StackAbilityKind::Triggered { .. }
                                | crate::state::StackAbilityKind::ReflexiveTriggered { .. })
                )
            }))
            && self.ability_for_subject(subject).is_some_and(|definition| {
                !definition.chooses_modes_on_resolution()
                    && definition
                        .mode_choice
                        .as_ref()
                        .is_some_and(|choice| choice.minimum == 0)
            })
    }

    fn choose_cast_cost(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        modes: &[ModeId],
        selections: &[ModeId],
    ) -> Option<MagicOutcome> {
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::blitz::can_elect(self, object, meta.player)
            && modes == super::blitz::cast_modes(self, object, meta.player)
        {
            return Some(super::blitz::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::web_slinging::can_elect(self, object, meta.player)
            && modes == super::web_slinging::CAST_OPTIONS
        {
            return Some(super::web_slinging::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::surge::can_elect(self, object, meta.player)
            && modes == super::surge::CAST_OPTIONS
        {
            return Some(super::surge::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::freerunning::can_elect(self, object, meta.player)
            && modes == super::freerunning::CAST_OPTIONS
        {
            return Some(super::freerunning::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::prowl::can_elect(self, object, meta.player)
            && modes == super::prowl::CAST_OPTIONS
        {
            return Some(super::prowl::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::spectacle::can_elect(self, object, meta.player)
            && modes == super::spectacle::CAST_OPTIONS
        {
            return Some(super::spectacle::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::dash::can_elect(self, object, meta.player)
            && modes == super::dash::cast_modes(self, object, meta.player)
        {
            return Some(super::dash::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::casualty::cost(self, object).is_some()
            && modes == super::casualty::cast_modes(self, object, meta.player)
        {
            return Some(super::casualty::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::offspring::cost(self, object).is_some()
            && modes == super::offspring::CAST_OPTIONS
        {
            return Some(super::offspring::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && super::warp::can_elect(self, object, meta.player)
            && modes == super::warp::cast_modes(self, object, meta.player)
        {
            return Some(super::warp::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && self
                .in_flight
                .as_ref()
                .is_some_and(|cursor| super::sneak::mode_contract(self, cursor).is_some())
        {
            return Some(super::sneak::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && (modes == super::emerge::CAST_OPTIONS || modes == [super::emerge::CAST_OPTIONS[1]])
            && super::emerge::cost_id(self, object).is_some()
        {
            return Some(super::emerge::resume(self, meta, object, selections));
        }
        if let super::in_flight::InFlightSubject::Cast(object) = subject
            && modes == super::evoke::CAST_OPTIONS
            && super::evoke::cost_id(self, object).is_some()
        {
            return Some(super::evoke::resume(self, meta, object, selections));
        }
        None
    }

    fn mode_subject_has_variable_cost(&self, subject: super::in_flight::InFlightSubject) -> bool {
        if matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) && super::cascade::is_free_cast(self, subject.object())
        {
            return false;
        }
        if let Some(variable) = super::casting_form::variable_cost(self, subject) {
            return variable;
        }
        match subject {
            super::in_flight::InFlightSubject::Cast(object) => self
                .selected_spell_face(object)
                .is_some_and(|face| self.pack.face_has_variable_mana_cost(face)),
            super::in_flight::InFlightSubject::CastBack(object) => self
                .card_definition(object)
                .is_some_and(|definition| self.pack.cast_back_has_variable_mana_cost(definition)),
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
                .is_some_and(|ability| self.pack.activation_has_variable_mana_cost(ability)),
            _ => false,
        }
    }
}
