impl MagicEngine {
    /// The announced cost and its still-unpaid part for the current payment.
    /// Both the display and recipient graph use this one rules calculation.
    pub(in crate::game) fn pending_payment_requirements(
        &self,
    ) -> Option<(Vec<ManaRequirement>, Vec<ManaRequirement>)> {
        self.pending_payment_quote()
            .map(|(cost, remaining, _)| (cost, remaining))
    }

    /// The requirements, remaining mana and life use the same cost alternative.
    pub(in crate::game) fn pending_payment_quote(
        &self,
    ) -> Option<(Vec<ManaRequirement>, Vec<ManaRequirement>, u64)> {
        self.pending_payment_cost(false)
    }

    /// An upper bound for the current sources using the recipient's entire
    /// pool, before restricting it to a valid explicit selection.
    pub(in crate::game) fn payment_possible_with_all_floating(&self) -> Option<bool> {
        self.pending_payment_cost(true)
            .map(|(_, remaining, _)| remaining.is_empty())
    }

    fn pending_payment_cost(
        &self,
        all_floating: bool,
    ) -> Option<(Vec<ManaRequirement>, Vec<ManaRequirement>, u64)> {
        let in_flight = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage else {
            return None;
        };
        if super::teamwork_announcement::offer(self, in_flight.subject, choices).precedes_targets()
        {
            return Some((Vec::new(), Vec::new(), 0));
        }
        if let Some(life) = super::draw_choose_cards_pay_life::payment_life(self, in_flight.subject)
            .or_else(|| super::destruction_life_payment::payment_life(self, in_flight.subject))
            .map(u64::from)
            .or_else(|| super::counter_unless_paid::life_payment_amount(self, in_flight.subject))
        {
            return Some((Vec::new(), Vec::new(), life));
        }
        // Both selection and display use every production cost alternative.
        // A generic-hybrid payment may satisfy a later alternative even when
        // the first printed alternative still lacks its colored mana.
        let is_cast = matches!(
            in_flight.subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        );
        let alternatives = if is_cast {
            self.player(in_flight.decision_player)?;
            self.displayed_spell_payments(in_flight, choices)?
        } else {
            super::payment_requirement::alternatives_for_subject(self, in_flight.subject, choices)?
                .into_iter()
                .map(|mana| (mana, 0))
                .collect()
        };
        let alternatives = if let Some(cost) = super::payment::assist::pending_cost(self) {
            vec![(cost, 0)]
        } else {
            alternatives
                .into_iter()
                .filter_map(|(cost, life)| {
                    super::payment::assist::adjust(self, in_flight.subject, &cost)
                        .map(|cost| (cost, life))
                })
                .collect()
        };
        let (mana, owed) = self.payment_mana_with_pool(all_floating)?;
        let permissions = if is_cast {
            self.pending_cast_mana_spend_permissions(in_flight)?
        } else {
            self.mana_spend_permissions_for_subject(in_flight.decision_player, in_flight.subject)
        };
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let mut first = None;
        for (requirements, life) in alternatives {
            let owing = requirements
                .iter()
                .copied()
                .chain(owed.iter().copied())
                .collect::<Vec<_>>();
            let remaining = super::mana::remaining_requirements(
                &mana,
                &owing,
                &spend_kind,
                &permissions,
                self.unlimited_mana_for(in_flight.decision_player),
            );
            if remaining.is_empty() {
                return Some((requirements, remaining, life));
            }
            first.get_or_insert((requirements, remaining, life));
        }
        first
    }

    /// The ways to pay a spell that the payment shows: those whose life the
    /// caster can pay. A spell whose total cost has more life than the caster
    /// has shows that cost, which no payment pays (rule 119.4).
    fn displayed_spell_payments(
        &self,
        in_flight: &super::in_flight::InFlightAction,
        choices: &StackChoices,
    ) -> Option<Vec<(Vec<ManaRequirement>, u64)>> {
        let options =
            self.spell_payment_options_with_static_modifiers(in_flight.subject, choices)?;
        let mut payable = Vec::with_capacity(options.len());
        let mut others = Vec::new();
        for (mana, _, life) in options {
            let life = u64::from(life);
            if self.can_pay_subject_life(in_flight.decision_player, life, in_flight.subject) {
                payable.push((mana, life));
            } else {
                others.push((mana, life));
            }
        }
        Some(if payable.is_empty() { others } else { payable })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_payment(&self) -> Option<PendingManaPaymentDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::Payment(_) = &in_flight.stage else {
            return None;
        };
        let life_payment =
            super::counter_unless_paid::pays_life_on_resolution(self, in_flight.subject)
                || super::destruction_life_payment::pays_life_on_resolution(
                    self,
                    in_flight.subject,
                )
                || super::draw_choose_cards_pay_life::pays_life_on_resolution(
                    self,
                    in_flight.subject,
                );
        let mut sources = if life_payment {
            Vec::new()
        } else {
            self.payable_mana_abilities_for_subject(
                in_flight.decision_player,
                in_flight.subject,
                &in_flight.activated_mana_abilities,
            )
        };
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = in_flight.subject
            && let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage
            && self.additional_costs_satisfied(
                in_flight.decision_player,
                in_flight.subject,
                choices,
            )
            && self
                .requirements_for_subject(in_flight.subject, choices)
                .is_some_and(|requirements| requirements.is_empty())
        {
            sources.extend(
                self.effective_mana_ability_kind_choices(
                    activation.source,
                    activation.ability_ordinal,
                )
                .into_iter()
                .map(|kind| ManaAbilityActivation {
                    source: activation.source,
                    ability_ordinal: activation.ability_ordinal,
                    mana_kind: Some(kind),
                    sacrifice: None,
                    counters_removed: None,
                }),
            );
        }
        // A structural color choice can produce nothing in this position
        // (for example an opponent-land-dependent source). Presentation and
        // the graph must use the same ordered resource offers. Keep query
        // failures visible to the checked boundary instead of treating them
        // as a proven empty production.
        let stable_simple_mana = !crate::state::verifying_memos()
            && self.characteristic_rules.no_rooms
            && self.rules_query().has_stable_battlefield();
        sources.retain(|source| {
            if stable_simple_mana
                && source.mana_kind.is_none()
                && source.sacrifice.is_none()
                && source.counters_removed.is_none()
                && self.simple_tap_mana_source(*source).is_some()
            {
                return true;
            }
            !self
                .mana_production(*source)
                .is_ok_and(|production| production.units().is_empty())
        });
        if let super::in_flight::InFlightSubject::Cast(object) = in_flight.subject
            && let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage
            && in_flight.assist.is_none()
            && in_flight.cast_face.is_none()
            && choices.has_no_cost_elections()
            && choices.ordered_objects.is_empty()
            && self
                .plain_hand_spell_info(Some(in_flight.decision_player), object)
                .is_some()
        {
            return Some(PendingManaPaymentDecision {
                teamwork_available: super::TeamworkAvailability::Unavailable,
                replicate_available: Vec::new(),
                bargain_available: false.into(),
                buyback_available: false,
                kicker_available: false,
                second_kicker_available: false,
                id: in_flight.decision,
                player: in_flight.decision_player,
                authority: self.decision_authority(in_flight.decision_player)?,
                subject: super::PaymentSubject::Spell(object),
                sources,
                special_sources: Vec::new(),
                sacrifices: Vec::new(),
                counters: Vec::new(),
                expected_revision: in_flight.decision_revision,
                cancelable: true,
            });
        }
        self.pending_payment_slow(in_flight, life_payment, sources)
    }

    #[cold]
    #[inline(never)]
    fn pending_payment_slow(
        &self,
        in_flight: &super::in_flight::InFlightAction,
        life_payment: bool,
        sources: Vec<ManaAbilityActivation>,
    ) -> Option<PendingManaPaymentDecision> {
        let mut result = PendingManaPaymentDecision {
            teamwork_available: match &in_flight.stage { super::in_flight::InFlightStage::Payment(choices) => super::teamwork_announcement::offer(self, in_flight.subject, choices), _ => super::TeamworkAvailability::Unavailable },
            replicate_available: super::replicate::available(self, in_flight.subject),
            bargain_available: (super::bargain::elects_at_payment(self, in_flight.subject)
                && matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices) if !choices.bargained.is_paid() && choices.ordered_objects.is_empty())).into(),
            buyback_available: self.buyback_cost(in_flight.subject).is_some()
                && matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices) if !choices.buyback_paid),
            kicker_available: matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices)
                    if super::kicker_components::can_elect(self, in_flight.decision_player, in_flight.subject, choices))
                && matches!(in_flight.subject, super::in_flight::InFlightSubject::Cast(object)
                if self.card_definition(object)
                    .and_then(|definition| self.pack.default_face(definition))
                    .is_some_and(|face| face.kicker_cost.is_some_and(|cost| cost.repeatable
                        || matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices) if choices.first_kicks() == 0)))),
            second_kicker_available: matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices)
                    if super::kicker_components::can_elect_second(self, in_flight.subject, choices)),
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            subject: match in_flight.subject {
                super::in_flight::InFlightSubject::Cast(object)
                | super::in_flight::InFlightSubject::CastBack(object)
                | super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                    super::PaymentSubject::Spell(object)
                }
                super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                    super::PaymentSubject::ActivatedAbility(activation)
                }
                super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                    super::PaymentSubject::ResolutionAbility(object)
                }
                super::in_flight::InFlightSubject::PlayLand(_)
                | super::in_flight::InFlightSubject::TurnUntap(_)
                | super::in_flight::InFlightSubject::TriggerPlacement(_)
                | super::in_flight::InFlightSubject::ReturnEntry(_)
                | super::in_flight::InFlightSubject::TurnBoundary
                | super::in_flight::InFlightSubject::OpeningHand
                | InFlightSubject::CombatDamage
                | InFlightSubject::CombatDamageAssignment => return None,
                InFlightSubject::CombatDeclaration => super::PaymentSubject::CombatDeclaration,
                super::in_flight::InFlightSubject::SpecialAction(effect) => {
                    super::PaymentSubject::SpecialAction(effect)
                }
            },
            sources,
            special_sources: if life_payment {
                Vec::new()
            } else {
                super::controlled_play::special_mana_sources(self, in_flight)
            },
            sacrifices: self.pending_additional_cost_objects(
                in_flight.decision_player,
                in_flight.subject,
                match &in_flight.stage {
                    super::in_flight::InFlightStage::Payment(choices) => choices,
                    _ => unreachable!("payment stage"),
                },
            ),
            counters: match &in_flight.stage {
                super::in_flight::InFlightStage::Payment(choices) => self.pending_counter_picks(
                    in_flight.decision_player,
                    in_flight.subject,
                    choices,
                ),
                _ => unreachable!("payment stage"),
            },
            expected_revision: in_flight.decision_revision,
            cancelable: !super::controlled_play::is_instructed_cast(self, in_flight.subject)
                || super::controlled_play::retry::can_restart(self),
        };
        if super::payment::assist::awaiting(self) {
            result.cancelable = false;
        }
        if let Some(stage) = super::payment::assist::current_stage(self) {
            result.special_sources.clear();
            result.sacrifices.clear();
            result.counters.clear();
            match stage {
                super::AssistManaStage::AssistantMana | super::AssistManaStage::CasterMana => {
                    if let Some(staged) =
                        super::payment::assist::projected_caster_sources(self, in_flight).ok()?
                    {
                        result.sources = staged;
                    } else {
                        let actual_mana =
                            self.structurally_available_mana_abilities(in_flight.decision_player);
                        result.sources.retain(|source| actual_mana.contains(source));
                    }
                }
                super::AssistManaStage::Contribution => result.sources.clear(),
            }
        }
        if result.teamwork_available.precedes_targets() {
            result.sources.clear();
            result.special_sources.clear();
            result.sacrifices.clear();
            result.counters.clear();
            result.kicker_available = false;
            result.second_kicker_available = false;
            result.buyback_available = false;
            result.bargain_available = false.into();
        }
        Some(result)
    }

    /// The floating mana a payment by `player` chose, split from the rest of
    /// their pool: what `in_flight` recorded, when it is that player's
    /// payment, and nothing otherwise.
    pub(super) fn chosen_floating(
        &self,
        in_flight: Option<&super::in_flight::InFlightAction>,
        player: vizier_core::PlayerId,
    ) -> Option<super::mana_floating::Floating> {
        let pool = &self.player(player)?.mana;
        let spent = in_flight
            .filter(|value| {
                value.decision_player == player
                    && matches!(value.stage, super::in_flight::InFlightStage::Payment(_))
            })
            .map_or(&[][..], |value| value.spent_floating.as_slice());
        super::mana_floating::split(pool, spent)
    }

    /// The floating mana a payment by `player` chose, as
    /// [`Self::chosen_floating`], or none of it when the choices no longer
    /// fit the pool: the commit then pays with what the sources make, or is
    /// refused.
    pub(super) fn floating_for(
        &self,
        in_flight: Option<&super::in_flight::InFlightAction>,
        player: vizier_core::PlayerId,
    ) -> super::mana_floating::Floating {
        self.chosen_floating(in_flight, player)
            .unwrap_or_else(|| super::mana_floating::Floating {
                chosen: Vec::new(),
                kept: self
                    .player(player)
                    .map(|state| state.mana.clone())
                    .unwrap_or_default(),
            })
    }

    /// What the payment in flight has to spend -- the floating mana chosen,
    /// then what each chosen source makes -- and the costs of those sources
    /// that mana could not pay, which the payment still owes.
    fn payment_mana_with_pool(
        &self,
        all_floating: bool,
    ) -> Option<(Vec<ManaUnit>, Vec<crate::state::ManaRequirement>)> {
        let in_flight = self.in_flight.as_ref()?;
        let player = in_flight.decision_player;
        let mut mana = if all_floating {
            self.player(player)?.mana.clone()
        } else {
            self.chosen_floating(Some(in_flight), player)?.chosen
        };
        let mut owed = Vec::new();
        let permissions = self.mana_spend_permissions(player);
        let unlimited = self.unlimited_mana_for(player);
        for activation in &in_flight.activated_mana_abilities {
            let cost = self.mana_activation_requirements(*activation)?;
            if !cost.is_empty() {
                match super::mana::spend_mana(
                    &mana,
                    &cost,
                    &self.mana_spend_kind_for_activation_source(activation.source),
                    &permissions,
                    unlimited,
                ) {
                    Some(payment) => mana = payment.remaining,
                    None => owed.extend(cost),
                }
            }
            mana.extend(self.mana_units(*activation)?);
        }
        super::life_paid_mana::extend_payment_sources(
            self,
            player,
            &in_flight.activated_special_mana,
            &mut mana,
            &mut Vec::new(),
        )
        .ok()?;
        Some((mana, owed))
    }

    pub(super) fn in_flight_mana(&self) -> Option<Vec<ManaUnit>> {
        let in_flight = self.in_flight.as_ref()?;
        self.mana_after_payment_activations_for_subject(
            in_flight.decision_player,
            in_flight.subject,
            &in_flight.activated_mana_abilities,
            &in_flight.activated_special_mana,
        )
    }
}
