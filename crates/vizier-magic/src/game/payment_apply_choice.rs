impl MagicEngine {
    pub(super) fn apply_payment_choice(
        &mut self,
        meta: MagicCommandMeta,
        choice: ManaPaymentChoice,
    ) -> MagicOutcome {
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        let (subject, decision_player, origin) =
            (in_flight.subject, in_flight.decision_player, in_flight.meta);
        if !super::mana_floating::assignments_allowed(&choice, in_flight) {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        if let Some(outcome) =
            super::draw_choose_cards_pay_life::payment_choice(self, meta, &choice)
        {
            return outcome;
        }
        if let Some(outcome) = super::payment::assist::answer(self, &choice) {
            return outcome;
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        match &in_flight.stage {
            super::in_flight::InFlightStage::ValueChoice { .. } => {
                return faulted(EngineFault::DecisionRouting);
            }
            super::in_flight::InFlightStage::Payment(_) => {}
            super::in_flight::InFlightStage::CoinFlipDecision { .. }
            | super::in_flight::InFlightStage::Modes { .. }
            | super::in_flight::InFlightStage::EntryValues(_)
            | super::in_flight::InFlightStage::Variables { .. }
            | super::in_flight::InFlightStage::Targets { .. }
            | super::in_flight::InFlightStage::ObjectChoice { .. }
            | super::in_flight::InFlightStage::PlayerChoice { .. }
            | super::in_flight::InFlightStage::TapStateChoice { .. }
            | super::in_flight::InFlightStage::TextWordChoice { .. }
            | super::in_flight::InFlightStage::ManaAbilityChoice { .. }
            | super::in_flight::InFlightStage::DamageOrder { .. }
            | super::in_flight::InFlightStage::ReplacementChoice { .. }
            | super::in_flight::InFlightStage::ObjectGroupChoice { .. }
            | super::in_flight::InFlightStage::ProliferateChoice { .. }
            | super::in_flight::InFlightStage::VentureChoice { .. }
            | super::in_flight::InFlightStage::TriggerOrder { .. }
            | super::in_flight::InFlightStage::ComponentChoice { .. }
            | super::in_flight::InFlightStage::DiscardPlacementChoice { .. } => {
                return rejected(CommandRejection::IllegalPaymentDecision);
            }
        }
        if in_flight.assist.is_some()
            && matches!(
                choice,
                ManaPaymentChoice::Teamwork
                    | ManaPaymentChoice::Replicate { .. }
                    | ManaPaymentChoice::Kick
                    | ManaPaymentChoice::KickSecond
                    | ManaPaymentChoice::Bargain
                    | ManaPaymentChoice::Buyback
                    | ManaPaymentChoice::Splice { .. }
            )
        {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        if let Some(outcome) = super::teamwork_announcement::answer(self, &choice) {
            return outcome;
        }
        // A payment finishes as the command it belongs to, as a target
        // choice does: the payer may be answering for another player, whose
        // spell the rules have them control. A refused payment leaves the
        // prompt as it was.
        match choice {
            ManaPaymentChoice::Assist { player } => super::payment::assist::choose(self, player),
            ManaPaymentChoice::Contribute { .. } => {
                rejected(CommandRejection::IllegalPaymentDecision)
            }
            ManaPaymentChoice::Splice {
                source,
                ability_ordinal,
            } => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                super::splice::elect(self, subject, &choices, source, ability_ordinal)
            }
            ManaPaymentChoice::Bargain => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                super::bargain::elect(self, subject, &choices)
            }
            ManaPaymentChoice::Teamwork => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                super::teamwork::elect(self, subject, &choices)
            }
            ManaPaymentChoice::Buyback => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                self.elect_buyback(subject, &choices)
            }
            ManaPaymentChoice::Kick => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                self.apply_kicker_payment_choice(subject, &choices)
            }
            ManaPaymentChoice::KickSecond => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                self.apply_second_kicker_payment_choice(subject, &choices)
            }
            ManaPaymentChoice::Replicate { ability } => {
                super::replicate::elect(self, subject, ability)
            }
            ManaPaymentChoice::PayLife => {
                let Some(choices) = self.payment_stack_choices() else {
                    return rejected(CommandRejection::IllegalPaymentDecision);
                };
                if matches!(subject, super::in_flight::InFlightSubject::Cast(_)) {
                    return phyrexian_cast::pay(self, meta, subject, &choices, true);
                }
                if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject {
                    if !self.additional_costs_satisfied(decision_player, subject, &choices) {
                        return rejected(CommandRejection::CannotPay);
                    }
                    let in_flight = self.in_flight.as_ref().expect("in-flight payment");
                    let Some((sources, _)) = self.phyrexian_life_payment_plan(
                        decision_player,
                        activation,
                        &choices,
                        &in_flight.activated_mana_abilities,
                        &in_flight.activated_special_mana,
                        &payment_protected_sources(&choices),
                    ) else {
                        return rejected(CommandRejection::CannotPay);
                    };
                    let Some(selection) = self.phyrexian_payment_selection(meta.player) else {
                        return rejected(CommandRejection::CannotPay);
                    };
                    if let Err(reason) = self.choose_floating_with(&selection.floating, &[]) {
                        return rejected(reason);
                    }
                    self.finish_activation_with_sources(
                        origin, activation, &choices, &sources, None, true,
                    )
                } else {
                    super::triggers::destroy_unless_paid::pay_life_choice(
                        self,
                        meta,
                        decision_player,
                        subject,
                        &choices,
                    )
                }
            }
            ManaPaymentChoice::Pay(selection) => {
                let before = self.in_flight.clone();
                let outcome = self.commit_selection(origin, decision_player, subject, &selection);
                if outcome.refused() {
                    self.in_flight = before;
                }
                outcome
            }
            ManaPaymentChoice::AutoPay { sacrifices } => {
                let before = self.in_flight.clone();
                let outcome = self.auto_pay(origin, decision_player, subject, &sacrifices);
                if outcome.refused() {
                    self.in_flight = before;
                }
                outcome
            }
            ManaPaymentChoice::Cancel => {
                if let Some(outcome) = super::resolution_evaluation::exile_play::cancel_cast(self) {
                    return outcome;
                }
                if super::resolution_evaluation::mana_payment::current(self).is_some() {
                    return super::resolution_evaluation::mana_payment::finish(
                        self,
                        meta,
                        subject.object(),
                        None,
                    );
                }
                if super::controlled_play::is_instructed_cast(self, subject) {
                    return super::controlled_play::retry::restart(self);
                }
                if let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject {
                    if super::counter_unless_paid::is_active_resolution_ability(self, object) {
                        super::counter_unless_paid::finish_declined_resolution_ability(
                            self, meta, object,
                        )
                    } else if super::combat_target_payment::is_active(self, object) {
                        super::combat_target_payment::finish_declined(self, meta, object)
                    } else {
                        self.finish_declined_resolution_payment(meta, object)
                    }
                } else if let super::in_flight::InFlightSubject::ResolutionSpell(object) = subject {
                    if super::destruction_life_payment::is_active(self, object) {
                        super::destruction_life_payment::finish_declined(self, meta, object)
                    } else if super::destruction_payment::is_active(self, object) {
                        super::destruction_payment::finish_declined(self, meta, object)
                    } else if super::combat_target_payment::is_active(self, object) {
                        super::combat_target_payment::finish_declined(self, meta, object)
                    } else if super::repeated_graveyard_choice::current_payment_choices(
                        self, object,
                    )
                    .is_some()
                    {
                        super::repeated_graveyard_choice::finish_declined(self, meta, object)
                    } else if super::resolution_staged_spell::requirements(
                        self.rules_query(),
                        object,
                    )
                    .is_some()
                    {
                        super::resolution_staged_spell::finish_declined(self, meta, object)
                    } else {
                        super::counter_unless_paid::finish_declined(self, meta, object)
                    }
                } else {
                    self.in_flight = None;
                    MagicOutcome::DecisionAborted
                }
            }
        }
    }

    fn apply_kicker_payment_choice(
        &mut self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> MagicOutcome {
        let InFlightSubject::Cast(object) = subject else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        let Some(definition) = self.card_definition(object) else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        let Some(cost) = self
            .pack
            .default_face(definition)
            .and_then(|face| face.kicker_cost)
        else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if !cost.repeatable && choices.first_kicks() > 0 {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let payer = self.in_flight.as_ref().map(|cursor| cursor.decision_player);
        if !payer.is_some_and(|player| {
            super::kicker_components::can_elect(self, player, subject, choices)
        }) {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let x_range = if super::kicker_variable::is_variable(self, subject)
            && !choices.variables.contains_key(&crate::state::VariableId(0))
        {
            let mut elected = choices.clone();
            elected.times_kicked = 1;
            let range = payer
                .ok_or(EngineFault::InvalidInFlightCursor)
                .and_then(|player| self.elected_x_range(player, subject, &elected));
            match range {
                Ok(Some(range)) => Some(range),
                Ok(None) => return rejected(CommandRejection::CannotPay),
                Err(error) => return faulted(error),
            }
        } else {
            None
        };
        let Some(in_flight) = self.in_flight.as_mut() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if let Err(error) = in_flight.record_kicker(cost.repeatable) {
            return faulted(error);
        }
        if let Some(range) = x_range {
            return super::kicker_variable::ask(self, range);
        }
        self.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }

    /// Elect the second kicker (rule 702.33b). Its cost is mana only.
    fn apply_second_kicker_payment_choice(
        &mut self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> MagicOutcome {
        if !super::kicker_components::can_elect_second(self, subject, choices) {
            return rejected(CommandRejection::IllegalPaymentDecision);
        }
        let Some(in_flight) = self.in_flight.as_mut() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        if let Err(error) = in_flight.record_second_kicker() {
            return faulted(error);
        }
        self.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    }
}

impl MagicEngine {
    /// The additional-cost choices of the payment in flight.
    fn payment_stack_choices_ref(&self) -> Option<&StackChoices> {
        match &self.in_flight.as_ref()?.stage {
            super::in_flight::InFlightStage::Payment(choices) => Some(choices),
            _ => None,
        }
    }

    fn payment_stack_choices(&self) -> Option<StackChoices> {
        self.payment_stack_choices_ref().cloned()
    }

    /// Stages `sacrifices` on the payment in flight.
    fn stage_sacrifices(
        &mut self,
        sacrifices: &[ObjectId],
    ) -> Result<(), super::mana_ability_activation::Refusal> {
        for object in sacrifices {
            self.stage_payment(super::PaymentPart::Sacrifice(*object))?;
        }
        if self.payment_stack_choices_ref().is_none() {
            return Err(super::mana_ability_activation::Refusal::Rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
        Ok(())
    }

    /// Stages the named counters and then the ones that leave no choice.
    fn stage_counter_picks(
        &mut self,
        payer: PlayerId,
        subject: super::in_flight::InFlightSubject,
        named: &[crate::state::CounterPick],
    ) -> Result<StackChoices, super::mana_ability_activation::Refusal> {
        for pick in named {
            self.stage_payment(super::PaymentPart::Counter(*pick))?;
        }
        let forced = match self.payment_stack_choices_ref() {
            Some(choices) => self.forced_counter_picks(payer, subject, choices),
            None => {
                return Err(super::mana_ability_activation::Refusal::Rejected(
                    CommandRejection::IllegalPaymentDecision,
                ));
            }
        };
        for pick in forced {
            self.stage_payment(super::PaymentPart::Counter(pick))?;
        }
        self.payment_stack_choices()
            .ok_or(super::mana_ability_activation::Refusal::Rejected(
                CommandRejection::IllegalPaymentDecision,
            ))
    }

    /// Commits `selection` as the whole payment in flight.
    fn commit_selection(
        &mut self,
        origin: MagicCommandMeta,
        decision_player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        selection: &super::PaymentSelection,
    ) -> MagicOutcome {
        if selection.sources.len() > 32 || selection.special_sources.len() > 32 {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        if !selection.triggered_mana.keys().all(|source| {
            selection
                .sources
                .iter()
                .any(|activation| activation.source == *source && !delve::is_delve(*activation))
        }) {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        if selection.phyrexian_life > 0
            && !self
                .payment_stack_choices_ref()
                .and_then(|choices| self.phyrexian_payment_options(subject, choices))
                .is_some_and(|options| {
                    options
                        .iter()
                        .any(|(_, _, life)| *life == selection.phyrexian_life)
                })
        {
            return rejected(CommandRejection::CannotPay);
        }
        if let Err(refusal) = self.stage_sacrifices(&selection.sacrifices) {
            return refusal.outcome();
        }
        let choices = match self.stage_counter_picks(decision_player, subject, &selection.counters)
        {
            Ok(choices) => choices,
            Err(refusal) => return refusal.outcome(),
        };
        // Each part is checked as a payment adds it: a source only while it
        // can still be activated, in order.
        for effect in &selection.special_sources {
            if let Err(refusal) = self.stage_payment(super::PaymentPart::Special(*effect)) {
                return refusal.outcome();
            }
        }
        for source in &selection.sources {
            let accepted = (!delve::is_delve(*source))
                .then(|| selection.triggered_mana.get(&source.source))
                .flatten();
            let staged = match accepted {
                Some(accepted) => {
                    self.stage_payment_source_with_rewards(*source, accepted.as_slice().into())
                }
                None => self.stage_payment(super::PaymentPart::Source(*source)),
            };
            if let Err(refusal) = staged {
                return refusal.outcome();
            }
        }
        if !self.additional_costs_satisfied(decision_player, subject, &choices) {
            return rejected(CommandRejection::CannotPay);
        }
        if matches!(
            subject,
            super::in_flight::InFlightSubject::ResolutionAbility(_)
                | super::in_flight::InFlightSubject::ResolutionSpell(_)
        ) && pays_life_on_resolution(self, subject)
        {
            return self.finish_paid_subject(origin, decision_player, subject, &choices, &[]);
        }
        if let Err(code) = self.choose_floating_with(&selection.floating, &[]) {
            return rejected(code);
        }
        // With what a search staged before it, which is how it walks a
        // payment; a player's payment staged only what it names.
        let sources = self
            .in_flight
            .as_ref()
            .map(|in_flight| in_flight.activated_mana_abilities.clone())
            .unwrap_or_default();
        if !selection.floating_assignments.is_empty() {
            let life = if selection.phyrexian_life == 0 {
                super::phyrexian_payment::LifePayment::ManaFirst
            } else {
                selection.phyrexian_life.into()
            };
            return self.finish_cast_with_payment(
                origin,
                subject,
                &choices,
                &sources,
                life,
                Some(selection),
            );
        }
        if selection.phyrexian_life > 0 {
            if !self
                .phyrexian_payment_options(subject, &choices)
                .is_some_and(|options| options.iter().any(|(_, _, life)| *life > 0))
            {
                return rejected(CommandRejection::CannotPay);
            }
            match subject {
                super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_) => self
                    .finish_cast_with_sources_preferring_life(
                        origin,
                        subject,
                        &choices,
                        &sources,
                        selection.phyrexian_life,
                    ),
                super::in_flight::InFlightSubject::ActivatedAbility(activation) => self
                    .finish_activation_with_sources(
                        origin,
                        activation,
                        &choices,
                        &sources,
                        None,
                        selection.phyrexian_life,
                    ),
                super::in_flight::InFlightSubject::SpecialAction(_)
                | super::in_flight::InFlightSubject::ResolutionAbility(_)
                | super::in_flight::InFlightSubject::ResolutionSpell(_)
                | super::in_flight::InFlightSubject::CombatDeclaration
                | super::in_flight::InFlightSubject::PlayLand(_)
                | super::in_flight::InFlightSubject::TurnUntap(_)
                | super::in_flight::InFlightSubject::CombatDamage
                | super::in_flight::InFlightSubject::CombatDamageAssignment
                | super::in_flight::InFlightSubject::ReturnEntry(_)
                | super::in_flight::InFlightSubject::TurnBoundary
                | super::in_flight::InFlightSubject::TriggerPlacement(_)
                | super::in_flight::InFlightSubject::OpeningHand => {
                    rejected(CommandRejection::CannotPay)
                }
            }
        } else {
            self.finish_paid_subject(origin, decision_player, subject, &choices, &sources)
        }
    }

    /// Commits the payment in flight as auto-pay plans it, sacrificing
    /// `sacrifices`.
    fn auto_pay(
        &mut self,
        origin: MagicCommandMeta,
        decision_player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        sacrifices: &[ObjectId],
    ) -> MagicOutcome {
        if let Err(refusal) = self.stage_sacrifices(sacrifices) {
            return refusal.outcome();
        }
        let choices = match self.stage_counter_picks(decision_player, subject, &[]) {
            Ok(choices) => choices,
            Err(refusal) => return refusal.outcome(),
        };
        if !self.additional_costs_satisfied(decision_player, subject, &choices) {
            return rejected(CommandRejection::CannotPay);
        }
        if matches!(
            subject,
            super::in_flight::InFlightSubject::ResolutionAbility(_)
                | super::in_flight::InFlightSubject::ResolutionSpell(_)
        ) && pays_life_on_resolution(self, subject)
        {
            return self.finish_paid_subject(origin, decision_player, subject, &choices, &[]);
        }
        if phyrexian_cast::applies(self, subject, &choices) {
            return phyrexian_cast::pay(self, origin, subject, &choices, false);
        }
        let Some(alternatives) =
            super::payment_requirement::alternatives_for_subject(self, subject, &choices)
        else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        let selected_empty = in_flight.activated_mana_abilities.is_empty();
        let sources =
            self.automatic_payment_sources(decision_player, subject, &choices, &alternatives);
        let Some(sources) = sources else {
            if let Some(selection) = self.phyrexian_payment_selection(origin.player) {
                return self.commit_selection(origin, decision_player, subject, &selection);
            }
            return rejected(CommandRejection::CannotPay);
        };
        // Floating mana can fuel a converter as well as pay the final cost.
        // Choose only what the selected plan needs, leaving the rest floating.
        let floating = if sources.is_empty() && selected_empty {
            self.choose_quoted_floating(&alternatives)
        } else {
            self.choose_floating_for_auto_pay_with_sources(&sources)
        };
        if floating.is_none() {
            return rejected(CommandRejection::CannotPay);
        }
        self.finish_paid_subject(origin, decision_player, subject, &choices, &sources)
    }

    /// The sources of the automatic payment of the payment in flight, with
    /// those that it activated already. The host pays with them, and a
    /// recipient that runs out of its walk follows them.
    pub(in crate::game) fn automatic_payment_sources(
        &self,
        decision_player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        alternatives: &[Vec<ManaRequirement>],
    ) -> Option<Vec<ManaAbilityActivation>> {
        let in_flight = self.in_flight.as_ref()?;
        let selected = &in_flight.activated_mana_abilities;
        let protected_sources = payment_protected_sources(choices);
        let quote = |selected: &[ManaAbilityActivation]| {
            alternatives.iter().find_map(|requirements| {
                self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
                    decision_player,
                    subject,
                    requirements,
                    selected,
                    &in_flight.activated_special_mana,
                    &protected_sources,
                )
            })
        };
        if !super::web_slinging::waiting_for_tap(self, choices) {
            return quote(selected);
        }
        // The creature that returns taps for mana first (rule 702.188a).
        let return_object = super::web_slinging::needs_tap(self, choices);
        self.payable_mana_abilities_for_subject(decision_player, subject, selected)
            .into_iter()
            .filter(|source| {
                Some(source.source) == return_object
                    && super::web_slinging::taps_for_return(self, *source)
            })
            .find_map(|source| {
                let mut sources = selected.clone();
                sources.push(source);
                quote(&sources)
            })
    }
}
