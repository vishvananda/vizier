/// Reusable cost context for walking simple zero-cost mana sources against a
/// single payment prompt without rebuilding payment views or cloning the
/// engine at every staged source.
pub(in crate::game) struct SimpleHandCast {
    pub(in crate::game) subject: super::in_flight::InFlightSubject,
    pub(in crate::game) target_group: Option<super::PendingTargetGroup>,
    pub(in crate::game) sources: Vec<(ManaAbilityActivation, ManaUnit)>,
}

pub(in crate::game) struct SimpleActivatedAbility {
    pub(in crate::game) subject: super::in_flight::InFlightSubject,
    pub(in crate::game) target_group: Option<super::PendingTargetGroup>,
    pub(in crate::game) free: bool,
    pub(in crate::game) sources: Vec<(ManaAbilityActivation, ManaUnit)>,
}

pub(in crate::game) struct SimplePaymentCostContext {
    alternatives: Vec<Vec<ManaRequirement>>,
    spend_kind: super::mana::ManaSpendKind,
    permissions: super::mana::ManaSpendPermissions,
    unlimited: super::mana::UnlimitedMana,
}

impl SimplePaymentCostContext {
    pub(in crate::game) fn remaining(&self, pool: &[ManaUnit]) -> Vec<ManaRequirement> {
        let mut first = None;
        for requirements in &self.alternatives {
            let remaining = super::mana::remaining_requirements(
                pool,
                requirements,
                &self.spend_kind,
                &self.permissions,
                self.unlimited,
            );
            if remaining.is_empty() {
                return remaining;
            }
            first.get_or_insert(remaining);
        }
        first.unwrap_or_default()
    }
}

impl MagicEngine {
    pub(in crate::game) fn has_counted_mana_sources(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        available: &[ManaAbilityActivation],
    ) -> bool {
        sources::CountedPlanProbe::for_offers(self, player, subject, available).is_some()
    }

    pub(in crate::game) fn simple_payment_cost_context(&self) -> Option<SimplePaymentCostContext> {
        let in_flight = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::Payment(choices) = &in_flight.stage else {
            return None;
        };
        if super::teamwork_announcement::offer(self, in_flight.subject, choices).precedes_targets()
        {
            return None;
        }
        if super::draw_choose_cards_pay_life::payment_life(self, in_flight.subject).is_some()
            || super::destruction_life_payment::payment_life(self, in_flight.subject).is_some()
            || super::counter_unless_paid::life_payment_amount(self, in_flight.subject).is_some()
        {
            return None;
        }
        if super::payment::assist::pending_cost(self).is_some() {
            return None;
        }
        let is_cast = matches!(
            in_flight.subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        );
        let alternatives = if is_cast {
            self.player(in_flight.decision_player)?;
            self.spell_payment_options_with_static_modifiers(in_flight.subject, choices)?
                .into_iter()
                .filter_map(|(mana, _, life)| {
                    let life = u64::from(life);
                    super::life_paid_mana::can_pay_life(
                        self.rules_query(),
                        in_flight.decision_player,
                        life,
                    )
                    .then_some(mana)
                })
                .collect::<Vec<_>>()
        } else {
            super::payment_requirement::alternatives_for_subject(self, in_flight.subject, choices)?
        };
        let alternatives = alternatives
            .into_iter()
            .filter_map(|cost| super::payment::assist::adjust(self, in_flight.subject, &cost))
            .collect::<Vec<_>>();
        if alternatives.is_empty() {
            return None;
        }
        let permissions = if is_cast {
            self.pending_cast_mana_spend_permissions(in_flight)?
        } else {
            self.mana_spend_permissions_for_subject(in_flight.decision_player, in_flight.subject)
        };
        let spend_kind = self.mana_spend_kind_for_subject(in_flight.subject);
        let unlimited = self.unlimited_mana_for(in_flight.decision_player);
        Some(SimplePaymentCostContext {
            alternatives,
            spend_kind,
            permissions,
            unlimited,
        })
    }

    /// Whether playing `object` as a land from `player`'s hand is guaranteed
    /// to complete in a single step without opening an entry choice or
    /// replacement prompt.
    pub(in crate::game) fn can_defer_simple_play_land(
        &self,
        player: PlayerId,
        object: vizier_core::ObjectId,
    ) -> bool {
        if self.in_flight.is_some()
            || self.decision_authority(player) != Some(player)
            || self.priority_holder() != Some(player)
            || !self.sorcery_timing(player)
            || !self.object_in_player_region(object, crate::state::ZoneKind::Hand, player)
        {
            return false;
        }
        let Some(definition) = self.card_definition(object) else {
            return false;
        };
        let Some(card) = self.pack.catalog().card(definition) else {
            return false;
        };
        if card.faces.len() != 1 || !self.pack.is_land(definition) {
            return false;
        }
        let Some(face) = self.pack.default_face(definition) else {
            return false;
        };
        let catalog = self.pack.catalog();
        if face.abilities.iter().any(|&ability_id| {
            catalog.ability(ability_id).is_some_and(|ability| {
                matches!(ability.kind, vizier_content_magic::AbilityKind::Static)
            })
        }) {
            return false;
        }
        if super::land_entry_values::choices(self, object, None, player, &[])
            .is_some_and(|choices| !choices.is_empty())
        {
            return false;
        }
        let game = self.state.active_game_id();
        self.state
            .proposal_effect_candidates(game, vizier_rules::ProposalKind::ZoneMove)
            .is_empty()
    }

    /// Prepares an analytical description of a simple hand cast (`Cast(object)`
    /// with zero or one simple undivided target group and pure zero-cost tap
    /// mana sources) so search enumeration can emit complete decisions without
    /// forking and committing every announcement eagerly.
    pub(in crate::game) fn prepare_simple_hand_cast(
        &self,
        player: PlayerId,
        object: vizier_core::ObjectId,
    ) -> Option<SimpleHandCast> {
        if self.in_flight.is_some()
            || self.decision_authority(player) != Some(player)
            || self.priority_holder() != Some(player)
            || !self.object_in_player_region(object, crate::state::ZoneKind::Hand, player)
            || !self
                .player(player)
                .is_some_and(|state| state.mana.is_empty())
        {
            return None;
        }
        let definition = self.card_definition(object)?;
        let subject = super::in_flight::InFlightSubject::Cast(object);
        let empty = crate::state::StackChoices::default();
        let plain_fixed = self
            .plain_hand_spell_info(Some(player), object)
            .is_some_and(|info| info.has_fixed_mana_cost);
        // Exclude alternate/optional/modal/variable/additional/exotic forms.
        if plain_fixed {
            if self
                .pack
                .get(definition)
                .is_none_or(|card| !card.casting_restrictions.is_empty())
                || super::triggers::destroy_unless_paid::payable_life(self, subject).is_some()
                || super::draw_choose_cards_pay_life::payment_life(self, subject).is_some()
                || super::destruction_life_payment::payment_life(self, subject).is_some()
                || super::counter_unless_paid::life_payment_amount(self, subject).is_some()
            {
                return None;
            }
        } else if self.pack.split_halves(definition).is_some()
            || super::offered_cost::election(self, player, subject).is_some()
            || super::blitz::can_elect(self, object, player)
            || super::freerunning::can_elect(self, object, player)
            || super::prowl::can_elect(self, object, player)
            || super::spectacle::can_elect(self, object, player)
            || super::dash::can_elect(self, object, player)
            || super::casualty::cost(self, object).is_some()
            || super::offspring::cost(self, object).is_some()
            || super::warp::can_elect(self, object, player)
            || super::sneak::can_elect(self, object, player)
            || super::web_slinging::can_elect(self, object, player)
            || super::surge::can_elect(self, object, player)
            || super::emerge::can_elect(self, object, player)
            || super::evoke::can_elect(self, object, player)
            || super::mutate::definition(self.rules_query(), object).is_some()
            || super::adventure_layout::spell_face(&self.pack, definition).is_some()
            || super::bestow::cost_id(self, object).is_some()
            || super::casting_form::cost_id(self, subject).is_some()
            || super::spree::has_cost(self, subject)
            || self.subject_has_variable_cost(subject)
            || self
                .selected_spell_face(object)
                .and_then(|face| self.pack.catalog().face(face))
                .is_some_and(|face| face.gift.is_some())
            || super::teamwork_announcement::offer(self, subject, &empty).is_available()
            || super::casting_branch::has_cost(self, subject)
            || self
                .ability_for_subject(subject)
                .and_then(vizier_content_magic::AbilityDefinition::announcement_mode_choice)
                .is_some()
            || super::payment::delve::applies(self, player, subject)
            || super::controlled_play::is_instructed_cast(self, subject)
            || self.pack.has_keyword(definition, "Assist")
            || super::bargain::available(self, subject)
            || self.buyback_cost(subject).is_some()
            || !super::replicate::available(self, subject).is_empty()
            || self
                .pack
                .default_face(definition)
                .is_some_and(|face| face.kicker_cost.is_some())
            || self.subject_requires_cost_choice(subject)
            || self
                .additional_costs_for_subject(subject, &empty)
                .is_some_and(|costs| !costs.is_empty())
            || !self
                .pending_additional_cost_objects(player, subject, &empty)
                .is_empty()
            || !self
                .pending_counter_picks(player, subject, &empty)
                .is_empty()
            || !super::life_paid_mana::payment_sources(self, player, &[]).is_empty()
            || self.pack.has_phyrexian_costs
                && self
                    .phyrexian_life_only_options(subject, &empty)
                    .is_some_and(|opts| !opts.is_empty())
            || super::triggers::destroy_unless_paid::payable_life(self, subject).is_some()
            || super::draw_choose_cards_pay_life::payment_life(self, subject).is_some()
            || super::destruction_life_payment::payment_life(self, subject).is_some()
            || super::counter_unless_paid::life_payment_amount(self, subject).is_some()
        {
            return None;
        }
        if self.ability_for_subject(subject).is_some_and(|ability| {
            ability
                .targets
                .iter()
                .any(|spec| spec.chooser != vizier_content_magic::TargetChooser::AbilityController)
        }) {
            return None;
        }
        let target_groups = self.legal_target_groups_for_subject_with_choices(subject, &empty);
        let single_target_group = match target_groups.as_slice() {
            [] => None,
            [group]
                if group.minimum == 1
                    && group.maximum == 1
                    && !group.ordered
                    && !group.allow_repeated
                    && self.target_division_total(subject, &empty).is_none()
                    && group.candidate_partitions.is_empty()
                    && group.relations.is_empty()
                    && !group.legal_targets.is_empty() =>
            {
                Some(group.clone())
            }
            _ => return None,
        };
        // Collect payable mana sources for this cast subject and require every
        // source to be a simple zero-cost single-unit tap permanent.
        let mut sources = self.payable_mana_abilities_for_subject(player, subject, &[]);
        sources.retain(|source| {
            !self
                .mana_production_for(player, *source)
                .is_ok_and(|production| production.units().is_empty())
        });
        if sources.is_empty() {
            return None;
        }
        let full_candidates = self.payment_mana_candidates(player, subject, true);
        if full_candidates.len() != sources.len()
            || !full_candidates.iter().all(|cand| sources.contains(cand))
            || self.has_counted_mana_sources(player, subject, &sources)
        {
            return None;
        }
        let mut units = Vec::with_capacity(sources.len());
        for &activation in &sources {
            if activation.sacrifice.is_some()
                || activation.counters_removed.is_some()
                || super::payment::delve::is_delve(activation)
                || super::payment::convoke::is_tapping(activation)
                || self.is_zone_card(activation.source)
                || self.mana_activation_disposes_object(activation, activation.source)
                || self.mana_source_life_cost(activation) != 0
                || !self
                    .mana_activation_requirements(activation)
                    .is_some_and(|reqs| reqs.is_empty())
                || !self
                    .optional_triggered_mana_selections_for(player, activation)
                    .is_ok_and(|opts| opts.is_empty())
            {
                return None;
            }
            let Ok(super::payment::ManaProductionQuery::Single(unit)) =
                self.mana_production_for(player, activation)
            else {
                return None;
            };
            units.push((activation, unit));
        }
        Some(SimpleHandCast {
            subject,
            target_group: single_target_group,
            sources: units,
        })
    }

    /// Builds a [`SimplePaymentCostContext`] for a simple hand cast with the
    /// chosen `choices` (empty for untargeted spells, or the selected target
    /// for targeted spells). Returns `None` if the spell is free, requires
    /// life, or cannot be represented as pure mana requirements.
    pub(in crate::game) fn simple_cast_payment_cost_context(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &crate::state::StackChoices,
    ) -> Option<SimplePaymentCostContext> {
        let options = self.spell_payment_options_with_static_modifiers(subject, choices)?;
        if options.is_empty() || options.iter().any(|(_, _, life)| *life != 0) {
            return None;
        }
        let alternatives: Vec<Vec<ManaRequirement>> =
            options.into_iter().map(|(mana, _, _)| mana).collect();
        if alternatives.iter().any(Vec::is_empty) {
            return None;
        }
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        let spend_kind = self.mana_spend_kind_for_subject(subject);
        let unlimited = self.unlimited_mana_for(player);
        Some(SimplePaymentCostContext {
            alternatives,
            spend_kind,
            permissions,
            unlimited,
        })
    }

    /// Prepares an analytical description of a simple battlefield activated
    /// ability (free mana cost or pure zero-cost tap mana sources, zero or one
    /// simple target group) so search enumeration can emit complete decisions
    /// without forking and executing every announcement eagerly.
    pub(in crate::game) fn prepare_simple_activated_ability(
        &self,
        player: PlayerId,
        activation: super::AbilityActivation,
    ) -> Option<SimpleActivatedAbility> {
        let ability = self.effective_activated_ability_definition(
            activation.source,
            activation.ability_ordinal,
        )?;
        self.prepare_simple_activated_ability_with_def(player, activation, ability, false)
    }

    pub(in crate::game) fn prepare_simple_activated_ability_with_def(
        &self,
        player: PlayerId,
        activation: super::AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        already_checked_can_pay: bool,
    ) -> Option<SimpleActivatedAbility> {
        if self.in_flight.is_some()
            || self.decision_authority(player) != Some(player)
            || self.priority_holder() != Some(player)
            || self.source_ability_zone(activation.source)
                != Some(crate::state::ZoneKind::Battlefield)
        {
            return None;
        }
        let state = self.state.objects().get(activation.source)?;
        let card = state.representation.card_like()?;
        if card.face.face_down.is_some() {
            return None;
        }
        let activation_def = ability.activation.as_ref()?;
        if activation_def.is_mana_ability {
            return None;
        }
        if super::web_slinging::ability(self, activation.source)
            .is_some_and(|cost| cost.id == ability.id)
            || super::surge::ability(self, activation.source)
                .is_some_and(|surge| surge.id == ability.id)
            || super::emerge::ability(self, activation.source)
                .is_some_and(|emerge| emerge.id == ability.id)
            || super::attached_restriction_ignore::ability(self, activation).is_some()
        {
            return None;
        }
        if !already_checked_can_pay && !self.activation_source_can_pay(player, activation, ability)
        {
            return None;
        }
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        let empty = crate::state::StackChoices::default();
        if self.subject_has_variable_cost(subject)
            || ability.announcement_mode_choice().is_some()
            || ability
                .targets
                .iter()
                .any(|spec| spec.chooser != vizier_content_magic::TargetChooser::AbilityController)
            || self.subject_requires_cost_choice(subject)
            || self
                .additional_costs_for_subject(subject, &empty)
                .is_some_and(|costs| !costs.is_empty())
            || !self
                .pending_additional_cost_objects(player, subject, &empty)
                .is_empty()
            || !self
                .pending_counter_picks(player, subject, &empty)
                .is_empty()
            || super::teamwork_announcement::offer(self, subject, &empty).is_available()
            || super::payment::delve::applies(self, player, subject)
            || !super::life_paid_mana::payment_sources(self, player, &[]).is_empty()
            || (self.pack.has_phyrexian_costs
                && self
                    .phyrexian_life_payment_plan(player, activation, &empty, &[], &[], &[])
                    .is_some())
            || super::triggers::destroy_unless_paid::payable_life(self, subject).is_some()
            || super::draw_choose_cards_pay_life::payment_life(self, subject).is_some()
            || super::destruction_life_payment::payment_life(self, subject).is_some()
            || super::counter_unless_paid::life_payment_amount(self, subject).is_some()
        {
            return None;
        }
        if activation_def.source_disposition.leaves_battlefield()
            && !self
                .state
                .proposal_effect_candidates(
                    self.state.active_game_id(),
                    vizier_rules::ProposalKind::ZoneMove,
                )
                .is_empty()
        {
            return None;
        }
        let target_groups = self.legal_target_groups_for_subject_with_choices(subject, &empty);
        let single_target_group = match target_groups.as_slice() {
            [] => None,
            [group]
                if group.minimum == 1
                    && group.maximum == 1
                    && !group.ordered
                    && !group.allow_repeated
                    && self.target_division_total(subject, &empty).is_none()
                    && group.candidate_partitions.is_empty()
                    && group.relations.is_empty()
                    && !group.legal_targets.is_empty() =>
            {
                Some(group.clone())
            }
            _ => return None,
        };
        let fast_free = !crate::state::verifying_memos()
            && self.rules_query().has_static_free_battlefield()
            && activation_def.mana_cost.is_none()
            && activation_def.dynamic_mana_cost.is_none()
            && activation_def.variable_mana_cost_counter.is_none()
            && ability.additional_costs.is_empty()
            && ability.target_count_cost_increase.is_none();
        let free = fast_free || self.subject_cost_is_free(player, subject, &empty);
        if free {
            return Some(SimpleActivatedAbility {
                subject,
                target_group: single_target_group,
                free: true,
                sources: Vec::new(),
            });
        }
        if !self
            .player(player)
            .is_some_and(|state| state.mana.is_empty())
        {
            return None;
        }
        let mut sources = self.payable_mana_abilities_for_subject(player, subject, &[]);
        sources.retain(|source| {
            !self
                .mana_production_for(player, *source)
                .is_ok_and(|production| production.units().is_empty())
        });
        if sources.is_empty() {
            return None;
        }
        let conflicts_with_self = activation_def.taps_source
            || activation_def.untaps_source
            || activation_def.source_disposition.leaves_battlefield();
        if conflicts_with_self
            && sources
                .iter()
                .any(|source| source.source == activation.source)
        {
            return None;
        }
        let full_candidates = self.payment_mana_candidates(player, subject, true);
        if full_candidates.len() != sources.len()
            || !full_candidates.iter().all(|cand| sources.contains(cand))
            || self.has_counted_mana_sources(player, subject, &sources)
        {
            return None;
        }
        let mut units = Vec::with_capacity(sources.len());
        for &source_activation in &sources {
            if source_activation.sacrifice.is_some()
                || source_activation.counters_removed.is_some()
                || super::payment::delve::is_delve(source_activation)
                || super::payment::convoke::is_tapping(source_activation)
                || self.is_zone_card(source_activation.source)
                || self.mana_activation_disposes_object(source_activation, source_activation.source)
                || self.mana_source_life_cost(source_activation) != 0
                || !self
                    .mana_activation_requirements(source_activation)
                    .is_some_and(|reqs| reqs.is_empty())
                || !self
                    .optional_triggered_mana_selections_for(player, source_activation)
                    .is_ok_and(|opts| opts.is_empty())
            {
                return None;
            }
            let Ok(super::payment::ManaProductionQuery::Single(unit)) =
                self.mana_production_for(player, source_activation)
            else {
                return None;
            };
            units.push((source_activation, unit));
        }
        Some(SimpleActivatedAbility {
            subject,
            target_group: single_target_group,
            free: false,
            sources: units,
        })
    }

    pub(in crate::game) fn simple_activation_payment_cost_context(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &crate::state::StackChoices,
    ) -> Option<SimplePaymentCostContext> {
        let alternatives =
            super::payment_requirement::alternatives_for_subject(self, subject, choices)?;
        if alternatives.is_empty() || alternatives.iter().any(Vec::is_empty) {
            return None;
        }
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        let spend_kind = self.mana_spend_kind_for_subject(subject);
        let unlimited = self.unlimited_mana_for(player);
        Some(SimplePaymentCostContext {
            alternatives,
            spend_kind,
            permissions,
            unlimited,
        })
    }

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
                self.effective_mana_ability_kind_choices_for(
                    in_flight.decision_player,
                    activation.source,
                    activation.ability_ordinal,
                )
                .ok()?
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
        let stable_simple_mana =
            !crate::state::verifying_memos() && self.rules_query().has_static_free_battlefield();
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
                .mana_production_for(in_flight.decision_player, *source)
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
            kicker_available: matches!(in_flight.subject, super::in_flight::InFlightSubject::Cast(object)
                if self.card_definition(object)
                    .and_then(|definition| self.pack.default_face(definition))
                    .is_some_and(|face| face.kicker_cost.is_some_and(|cost| cost.repeatable
                        || matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices) if choices.first_kicks() == 0))))
                && matches!(&in_flight.stage, super::in_flight::InFlightStage::Payment(choices)
                    if super::kicker_components::can_elect(self, in_flight.decision_player, in_flight.subject, choices)),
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
            sacrifices: self.payment_object_offers(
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
            mana.extend(self.mana_units_for(player, *activation)?);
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
