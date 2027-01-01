#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    ActionOffer, ExecutionState, MagicEngine, MatchStatus, ObjectId, ObjectRole, OfferBuilder,
    PhaseKind, PlayerId, PriorityState, ViewerProjection, VisibleActionKind, ZoneKind,
    combination_label, mana_add_label, mana_output_label, priority_grant,
};
use vizier_content_magic::CardCastingRestriction;
use vizier_rules::TurnWindow;

#[cfg(test)]
#[path = "projection_exile_activation_tests.rs"]
mod exile_activation_tests;

impl MagicEngine {
    pub(super) fn project_actions(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
    ) -> Vec<ActionOffer> {
        if !matches!(self.state.status, MatchStatus::InProgress) {
            return Vec::new();
        }
        let mut builder = OfferBuilder::new(self.state.revision, priority_grant(self));
        if self.in_flight.is_some()
            || !matches!(self.active_game().execution, ExecutionState::Ready)
        {
            self.project_concession_action(viewer, &mut builder);
            return builder.finish();
        }
        if let Some(chooser) = crate::game::opening_start::chooser(self) {
            if viewer == chooser {
                builder.push(VisibleActionKind::PlayFirst, None, "Play first");
                builder.push(VisibleActionKind::DrawFirst, None, "Draw first");
            }
            self.project_concession_action(viewer, &mut builder);
            return builder.finish();
        }
        if crate::game::turn::opening_hands_pending(&self.state) {
            if crate::game::mulligan::next_player(self) == Some(viewer) {
                builder.push(VisibleActionKind::KeepOpeningHand, None, "Keep hand");
                if self.active_game().players[&viewer]
                    .opening_hand
                    .can_mulligan()
                {
                    builder.push(VisibleActionKind::Mulligan, None, "Mulligan");
                }
            }
            self.project_concession_action(viewer, &mut builder);
            return builder.finish();
        }
        // A controlled player is offered the concession alone (CR 723.6); the
        // controller has the offers of that player beside their own (723.8).
        for seat in self.seats_of(viewer) {
            if self.priority_holder() == Some(seat) {
                self.project_priority_actions(seat, projection, &mut builder, query);
            } else {
                self.project_declaration_action(seat, projection, &mut builder);
            }
        }
        self.project_concession_action(viewer, &mut builder);
        builder.finish()
    }

    /// Whether `viewer`, holding priority, would be offered a mana ability:
    /// the cheapest offer besides a pass to find, read exactly as
    /// [`Self::project_actions`] reads it, so that a search asking only
    /// whether anything but a pass is offered need not build every offer.
    pub(in crate::game) fn priority_mana_offer(&self, viewer: PlayerId) -> bool {
        if !matches!(self.state.status, MatchStatus::InProgress)
            || self.in_flight.is_some()
            || !matches!(self.active_game().execution, ExecutionState::Ready)
            || crate::game::turn::opening_hands_pending(&self.state)
        {
            return false;
        }
        let Some(holder) = self
            .priority_holder()
            .filter(|holder| self.authority_over(*holder) == viewer)
        else {
            return false;
        };
        if !crate::state::verifying_memos() && self.rules_query().has_static_free_battlefield() {
            let query = self.rules_query();
            for &obj in self.objects_in(self.location(ZoneKind::Battlefield, None)) {
                let Some(state) = self.state.objects().get(obj) else {
                    continue;
                };
                let ObjectRole::Permanent(perm) = &state.role else {
                    continue;
                };
                if perm.tapped || perm.phased_out || perm.base_controller != holder {
                    continue;
                }
                if !state.counters.is_empty()
                    || state
                        .designations
                        .iter()
                        .any(|d| !self.characteristic_rules.history_only(d.kind))
                {
                    continue;
                }
                let Some(card) = state.representation.card_like() else {
                    continue;
                };
                if card.copy.is_some() || card.face.face_down.is_some() {
                    continue;
                }
                if let Some(tap) = self
                    .pack
                    .face_spell_info(card.face.face)
                    .and_then(|info| info.simple_tap_mana)
                    && (!tap.is_creature
                        || query.continuously_controlled_since_controllers_turn(obj, holder))
                {
                    return true;
                }
            }
        }
        self.available_priority_mana_abilities(holder)
            .into_iter()
            .any(|activation| {
                self.can_offer_mana_source(holder, activation.source)
                    && self
                        .mana_production_for(holder, activation)
                        .is_ok_and(|production| {
                            production
                                != crate::game::payment::ManaProductionQuery::UnavailableChoice
                        })
            })
    }

    fn project_concession_action(&self, viewer: PlayerId, builder: &mut OfferBuilder) {
        // Concession is available independently of priority or a pending choice.
        // Search deliberately excludes this match control from game moves.
        if self.rules_query().player_is_playing(viewer) {
            builder.push(VisibleActionKind::Concede, None, "Concede");
        }
    }

    pub(super) fn project_priority_actions(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
    ) {
        self.project_priority_actions_inner(viewer, projection, builder, query, true);
    }

    /// Whether `viewer`, holding priority in a ready game, has no non-mana
    /// action other than passing priority. Skips standalone mana-ability
    /// enumeration, which search prunes when floating mana is pruned.
    pub(crate) fn priority_only_pass_ignoring_mana(&self, viewer: PlayerId) -> bool {
        let _span = crate::state::profile::span("priority_only_pass_no_mana");
        if !matches!(self.state.status, MatchStatus::InProgress)
            || self.in_flight.is_some()
            || self.cost_query_regions.is_some()
            || !matches!(self.active_game().execution, ExecutionState::Ready)
            || crate::game::opening_start::chooser(self).is_some()
            || crate::game::turn::opening_hands_pending(&self.state)
            || self.priority_holder() != Some(viewer)
        {
            return false;
        }
        if let Some(only_pass) =
            crate::game::direct_search::try_direct_priority_only_pass_ignoring_mana(self, viewer)
        {
            if crate::state::verifying_memos() {
                let mut projection = ViewerProjection::for_search_oneshot(viewer, 1);
                let mut builder = OfferBuilder::new(self.state.revision, priority_grant(self));
                let mut query = self.characteristic_query();
                self.project_priority_actions_inner(
                    viewer,
                    &mut projection,
                    &mut builder,
                    &mut query,
                    false,
                );
                assert_eq!(
                    only_pass,
                    builder.offers.len() == 1,
                    "direct priority_only_pass_ignoring_mana disagreed with project_priority_actions_inner"
                );
            }
            return only_pass;
        }
        let mut projection = ViewerProjection::for_search_oneshot(viewer, 1);
        let mut builder = OfferBuilder::new(self.state.revision, priority_grant(self));
        let mut query = self.characteristic_query();
        self.project_priority_actions_inner(
            viewer,
            &mut projection,
            &mut builder,
            &mut query,
            false,
        );
        builder.offers.len() == 1
    }

    fn project_priority_actions_inner(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
        include_mana: bool,
    ) {
        builder.push(VisibleActionKind::PassPriority, None, "Pass priority");
        let prohibited_expansions = {
            let _span = crate::state::profile::span("offers_expansions");
            self.prohibited_original_expansions().ok()
        };
        let lands_allowed = self.players_can_play_lands().unwrap_or(false)
            && self.lands_can_enter_battlefield().unwrap_or(false);
        let span_hand = crate::state::profile::span("offers_hand");
        let span_playable = crate::state::profile::span("offers_hand_playable");
        let hand = self.objects_in(self.location(ZoneKind::Hand, Some(viewer)));
        let extra = self.extra_playable_cards(viewer);
        drop(span_playable);
        let observer_free = self.rules_query().has_static_free_battlefield();
        let plain_stack = observer_free && self.stack_all_plain_hand_spells();
        let can_cache_hand_cast =
            projection.is_search() && !projection.needs_host_payment_plan() && observer_free;
        let mut hand_cast_cache: Vec<(vizier_content_magic::CardDefId, bool)> = Vec::new();
        for object in hand.iter().copied().chain(extra) {
            let _span_card = crate::state::profile::span("offers_hand_card");
            let Some(definition) = self.card_definition(object) else {
                continue;
            };
            let is_land = self.pack.is_land(definition);
            if let Some(back) = self.pack.cast_back_face(definition) {
                self.project_back_face_offers(
                    viewer,
                    object,
                    definition,
                    back,
                    lands_allowed,
                    prohibited_expansions.as_deref(),
                    projection,
                    builder,
                );
            }
            let in_own_hand = self.object_in_player_region(object, ZoneKind::Hand, viewer);
            if is_land
                && super::super::exile_play_permission::land_origin_allowed(self, viewer, object)
                && lands_allowed
                && !self.described_land_prohibited(viewer, object, None)
                && prohibited_expansions.as_deref().is_some_and(|prohibited| {
                    self.can_offer_land_with(viewer, definition, prohibited)
                })
            {
                builder.push(
                    VisibleActionKind::PlayLand,
                    Some(projection.handle(object)),
                    "Play land",
                );
            }
            // A land card with a spell face is played or cast.
            if prohibited_expansions.as_deref().is_some_and(|prohibited| {
                if is_land {
                    super::super::adventure_layout::is_land_with_spell_face(&self.pack, definition)
                        && super::super::adventure_layout::can_offer_adventure_spell(
                            self, viewer, object, prohibited,
                        )
                } else {
                    let cacheable = can_cache_hand_cast
                        && in_own_hand
                        && self.state.active_object(object).is_some_and(|state| {
                            state
                                .designations
                                .iter()
                                .all(|d| self.characteristic_rules.history_only(d.kind))
                                && state.counters.is_empty()
                                && state.representation.card_like().is_some_and(|card| {
                                    card.face.face_down.is_none()
                                        && card.copy.is_none()
                                        && match &card.substrate {
                                            crate::state::CardSubstrate::Components {
                                                arrangement:
                                                    crate::state::ComponentArrangement::Single {
                                                        ..
                                                    },
                                                ..
                                            } => true,
                                            crate::state::CardSubstrate::Components {
                                                arrangement:
                                                    crate::state::ComponentArrangement::Merged {
                                                        ..
                                                    }
                                                    | crate::state::ComponentArrangement::Melded {
                                                        ..
                                                    }
                                                    | crate::state::ComponentArrangement::Mutated {
                                                        ..
                                                    },
                                                ..
                                            }
                                            | crate::state::CardSubstrate::Token { .. }
                                            | crate::state::CardSubstrate::Virtual { .. }
                                            | crate::state::CardSubstrate::Opaque { .. } => false,
                                        }
                                })
                        });
                    if cacheable
                        && let Some(&(_, cached)) =
                            hand_cast_cache.iter().find(|&&(def, _)| def == definition)
                    {
                        if crate::state::verifying_memos() {
                            assert_eq!(
                                cached,
                                self.can_offer_cast_with(viewer, object, prohibited, plain_stack),
                                "cached hand cast offer disagreed with full evaluation"
                            );
                        }
                        return cached;
                    }
                    let offered = self.can_offer_cast_with(viewer, object, prohibited, plain_stack);
                    if cacheable {
                        hand_cast_cache.push((definition, offered));
                    }
                    offered
                }
            }) {
                // Search and the recipient client plan their own payments;
                // production validates the commit.
                let auto_payment_sources = if projection.needs_host_payment_plan() {
                    self.host_cast_auto_payment_sources(viewer, object, projection)
                } else {
                    Vec::new()
                };
                builder.push(
                    VisibleActionKind::CastSpell,
                    Some(projection.handle(object)),
                    "Cast spell",
                );
                builder
                    .offers
                    .last_mut()
                    .expect("inserted offer")
                    .auto_payment_sources = auto_payment_sources;
            }
            self.project_hand_special_actions(viewer, object, projection, builder);
        }
        drop(span_hand);
        if include_mana {
            let span_mana = crate::state::profile::span("offers_mana");
            for activation in self.available_priority_mana_abilities(viewer) {
                if self.can_offer_mana_source(viewer, activation.source) {
                    let production = {
                        let _span = crate::state::profile::span("mana_unit");
                        self.mana_production_for(viewer, activation).ok()
                    };
                    // Producing no mana is still a legal activation. Its costs can
                    // matter independently of the amount, such as tapping a source.
                    let Some(production) = production else {
                        continue;
                    };
                    if production == crate::game::payment::ManaProductionQuery::UnavailableChoice {
                        continue;
                    }
                    let _span = crate::state::profile::span("mana_push");
                    let label = match production.units() {
                        [] => std::borrow::Cow::Borrowed("Add no mana"),
                        [unit] if unit.amount.get() == 1 => {
                            std::borrow::Cow::Borrowed(mana_add_label(unit.kind))
                        }
                        units => std::borrow::Cow::Owned(format!(
                            "Add {}",
                            units
                                .iter()
                                .map(|unit| mana_output_label(unit.kind, unit.amount.get()))
                                .collect::<Vec<_>>()
                                .join(" + ")
                        )),
                    };
                    builder.push(
                        VisibleActionKind::ActivateManaAbility,
                        Some(projection.handle(activation.source)),
                        &label,
                    );
                    let offer = builder.offers.last_mut().expect("inserted offer");
                    offer.ability_ordinal = Some(activation.ability_ordinal);
                    offer.ability_definition = self
                        .effective_mana_ability_definition(
                            activation.source,
                            activation.ability_ordinal,
                        )
                        .map(|ability| ability.id);
                    offer.mana_kind = activation.mana_kind;
                    offer.triggered_mana_options =
                        self.project_optional_triggered_mana(viewer, activation, projection);
                }
            }
            drop(span_mana);
        }
        self.project_activated_ability_actions(viewer, projection, builder, query);
        super::morph::project_turn_up_actions(self, viewer, projection, builder);
        super::morph::project_agenda_actions(self, viewer, projection, builder);
        super::restriction_ignore::project(self, viewer, projection, builder);
        if self.rules_query().has_effects() {
            self.project_special_action_offers(viewer, builder);
        }
    }

    #[inline(never)]
    fn extra_playable_cards(&self, viewer: PlayerId) -> Vec<ObjectId> {
        let mut extra = Vec::new();
        for &object in self.objects_in(self.location(ZoneKind::Exile, None)) {
            if super::super::exile_play_permission::allows(self, viewer, object)
                || super::super::exile_play_permission::allows_land(self, viewer, object)
                || super::super::play_grant::names(self, viewer, object)
                || self
                    .card_definition(object)
                    .is_some_and(|definition| self.pack.is_land(definition))
                    && super::super::exile_play_permission::land_origin_allowed(
                        self, viewer, object,
                    )
            {
                extra.push(object);
            }
        }
        if let Some(&object) = self
            .objects_in(self.location(ZoneKind::Library, Some(viewer)))
            .last()
            && (super::super::library_top_permission::can_play_land(self, viewer, object)
                || super::super::library_top_permission::can_cast(self, viewer, object, false)
                || super::super::library_top_permission::can_cast(self, viewer, object, true))
        {
            extra.push(object);
        }
        for &object in self.objects_in(self.location(ZoneKind::Graveyard, Some(viewer))) {
            if graveyard_play_allowed(self, object, viewer) {
                extra.push(object);
            }
        }
        if self.rules_query().has_effects() {
            extra.extend(super::super::play_grant::in_other_graveyards(self, viewer));
        }
        if !self
            .objects_in(self.location(ZoneKind::Command, None))
            .is_empty()
        {
            extra.extend(super::super::commander_cast::castable_cards(self, viewer));
        }
        extra
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "outlined cold branch of project_priority_actions"
    )]
    fn project_back_face_offers(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        definition: vizier_content_magic::CardDefId,
        back: vizier_content_magic::FaceDefId,
        lands_allowed: bool,
        prohibited_expansions: Option<&[vizier_content_magic::ExpansionCode]>,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
    ) {
        let back_is_land = self.pack.is_land_face(back);
        if back_is_land
            && super::super::exile_play_permission::land_origin_allowed(self, viewer, object)
            && lands_allowed
            && !self.described_land_prohibited(viewer, object, Some(back))
            && prohibited_expansions
                .is_some_and(|prohibited| self.can_offer_land_with(viewer, definition, prohibited))
        {
            builder.push(
                VisibleActionKind::PlayBackFace,
                Some(projection.handle(object)),
                "Play back face",
            );
        }
        if !back_is_land
            && prohibited_expansions.is_some_and(|prohibited| {
                self.can_offer_cast_subject_with(viewer, object, prohibited, true)
            })
        {
            builder.push(
                VisibleActionKind::PlayBackFace,
                Some(projection.handle(object)),
                if vizier_content_magic::prototype_face(self.pack.catalog(), definition).is_some() {
                    "Cast prototype"
                } else {
                    "Cast back face"
                },
            );
        }
    }

    #[cold]
    #[inline(never)]
    fn host_cast_auto_payment_sources(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        projection: &mut ViewerProjection,
    ) -> Vec<u64> {
        let subject = crate::game::in_flight::InFlightSubject::Cast(object);
        if self.subject_has_variable_cost(subject) {
            return Vec::new();
        }
        self.requirements_options_with_static_modifiers(
            subject,
            &self.preflight_additional_cost_choices(
                viewer,
                subject,
                &crate::state::StackChoices::default(),
            ),
        )
        .and_then(|options| {
            options.into_iter().find_map(|(requirements, _)| {
                self.auto_pay_plan_for_subject_with_selected(viewer, subject, &requirements, &[])
            })
        })
        .unwrap_or_default()
        .into_iter()
        .map(|activation| projection.handle(activation.source))
        .collect()
    }

    #[inline(never)]
    fn project_hand_special_actions(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
    ) {
        super::morph::project_hand_action(self, viewer, object, projection, builder);
        if self.pack.has_suspend() {
            super::suspend::project_hand_action(self, viewer, object, projection, builder);
        }
        if self.object_in_player_region(object, ZoneKind::Hand, viewer) {
            super::foretell::project_hand_action(self, viewer, object, projection, builder);
        }
        super::plot::project_hand_action(self, viewer, object, projection, builder);
    }

    pub(super) fn project_optional_triggered_mana(
        &self,
        player: PlayerId,
        activation: crate::ManaAbilityActivation,
        projection: &mut ViewerProjection,
    ) -> Vec<crate::VisibleTriggeredManaSelection> {
        self.optional_triggered_mana_selections_for(player, activation)
            .unwrap_or_default()
            .into_iter()
            .map(|option| crate::VisibleTriggeredManaSelection {
                source: projection.handle(option.source),
                ability: option.ability,
                amount: option.amount,
                produced_kind: option.produced_kind,
            })
            .collect()
    }

    #[cold]
    #[inline(never)]
    fn project_special_action_offers(&self, viewer: PlayerId, builder: &mut OfferBuilder) {
        for (effect, _) in self.rules_query().effects() {
            if let Some(permission) = super::super::life_paid_mana::permission(self, effect) {
                if permission.controller == viewer
                    && super::super::life_paid_mana::can_pay_life(
                        self,
                        viewer,
                        u64::from(permission.life_cost),
                    )
                {
                    let label = super::super::life_paid_mana::action_label(&permission);
                    builder.push(VisibleActionKind::TakeSpecialAction, None, &label);
                    builder.offers.last_mut().expect("inserted offer").effect = Some(effect);
                }
                continue;
            }
            let Some(permission) = super::super::effect_action::payment_permission(self, effect)
            else {
                continue;
            };
            let subject = crate::game::in_flight::InFlightSubject::SpecialAction(effect);
            if permission.controller != viewer
                || !self.subject_can_pay(viewer, subject, &crate::state::StackChoices::default())
            {
                continue;
            }
            builder.push(
                VisibleActionKind::TakeSpecialAction,
                None,
                super::super::effect_action::payment_action_label(&permission),
            );
            builder.offers.last_mut().expect("inserted offer").effect = Some(effect);
        }
    }

    fn can_fast_skip_non_mana_ability_source(&self, source: ObjectId) -> bool {
        self.state.active_object(source).is_some_and(|state| {
            state.representation.card_like().is_some_and(|card| {
                card.face.face_down.is_none()
                    && card.copy.is_none()
                    && match &card.substrate {
                        crate::state::CardSubstrate::Components {
                            definition,
                            arrangement: crate::state::ComponentArrangement::Single { .. },
                            ..
                        }
                        | crate::state::CardSubstrate::Virtual { definition, .. } => !self
                            .pack
                            .card_may_have_non_mana_activated_ability(*definition),
                        crate::state::CardSubstrate::Components {
                            arrangement:
                                crate::state::ComponentArrangement::Merged { .. }
                                | crate::state::ComponentArrangement::Melded { .. }
                                | crate::state::ComponentArrangement::Mutated { .. },
                            ..
                        }
                        | crate::state::CardSubstrate::Token { .. }
                        | crate::state::CardSubstrate::Opaque { .. } => false,
                    }
            })
        })
    }

    #[inline(never)]
    fn project_activated_ability_actions(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
    ) {
        let _span = crate::state::profile::span("offers_abilities");
        let verifying = crate::state::verifying_memos();
        let observer_free = self.rules_query().has_static_free_battlefield();
        let battlefield_sources = self.objects_in(self.location(ZoneKind::Battlefield, None));
        let graveyard_sources = self.objects_in(self.location(ZoneKind::Graveyard, Some(viewer)));
        let hand_sources = self.objects_in(self.location(ZoneKind::Hand, Some(viewer)));
        // Exile is shared. Only enumerate a viewer's visible, face-up cards;
        // the ordinary activation checks below still decide whether each
        // printed ability is active and payable in this zone.
        let exile_location = self.location(ZoneKind::Exile, None);
        let exile_sources = if self.objects_in(exile_location).is_empty() {
            Vec::new()
        } else {
            self.retained_region_definitions(viewer, exile_location.region)
                .map(|(_, object, _)| object)
                .filter(|object| {
                    self.owner(*object) == Some(viewer)
                        && self.state.active_object(*object).is_some_and(|state| {
                            state
                                .representation
                                .card_like()
                                .is_some_and(|card| card.face.face_down.is_none())
                        })
                })
                .collect::<Vec<_>>()
        };
        for source in battlefield_sources
            .iter()
            .copied()
            .chain(graveyard_sources.iter().copied())
            .chain(hand_sources.iter().copied())
            .chain(exile_sources)
            .chain(super::super::commander_cast::castable_cards(self, viewer))
            .chain(emblem_sources(self, viewer))
        {
            let fast_skip = observer_free && self.can_fast_skip_non_mana_ability_source(source);
            if fast_skip && !verifying {
                continue;
            }
            let span_derive = crate::state::profile::span("offers_abilities_derive");
            let Some(current) = self
                .emblem_source(source)
                .map(std::sync::Arc::new)
                .or_else(|| query.derive_shared(source).ok())
            else {
                continue;
            };
            let Some(abilities) = self.effective_activated_abilities_from_current(source, &current)
            else {
                continue;
            };
            drop(span_derive);
            if fast_skip && verifying {
                assert!(
                    abilities.is_empty(),
                    "fast non-mana ability skip disagreed with derived abilities for {source:?}"
                );
            }
            for (ability_ordinal, ability) in abilities {
                let activation = crate::game::AbilityActivation {
                    source,
                    ability_ordinal,
                };
                if super::super::blitz::ability(self, source)
                    .is_some_and(|blitz| blitz.id == ability.id)
                    || super::super::emerge::ability(self, source)
                        .is_some_and(|emerge| emerge.id == ability.id)
                    || super::super::surge::ability(self, source)
                        .is_some_and(|surge| surge.id == ability.id)
                    || super::super::dash::ability(self, source)
                        .is_some_and(|dash| dash.id == ability.id)
                    || super::super::warp::ability(self, source)
                        .is_some_and(|warp| warp.id == ability.id)
                    || super::super::morph::is_morph_ability(self, ability)
                    || super::super::foretell::is_action(self, activation)
                    || super::super::plot::is_plot_action(self, activation)
                {
                    continue;
                }
                let subject = crate::game::in_flight::InFlightSubject::ActivatedAbility(activation);
                // Every check here is a conjunct, so they are ordered cheapest
                // first and the payment plan -- a search of its own -- runs
                // only for an ability that has already passed the rest. It
                // used to run first, for every ability of every permanent,
                // and on a Shandalar board that made this the single largest
                // cost of a search: 215,000 characteristic lookups a searched
                // decision, most of them planning payments for abilities whose
                // source was tapped or that had nothing to target.
                let span_source = crate::state::profile::span("offers_abilities_source");
                if !self.activation_source_can_pay(viewer, activation, ability) {
                    continue;
                }
                drop(span_source);
                let span_costs = crate::state::profile::span("offers_abilities_costs");
                // An offer of {0} is never harder to pay than the keyword cost.
                let choices = self.announcement_choices(viewer, activation);
                let variable_cost =
                    choices.offered.is_none() && self.subject_has_variable_cost(subject);
                if !variable_cost
                    && !self.additional_costs_have_completion(viewer, subject, &choices)
                {
                    continue;
                }
                drop(span_costs);
                let span_targets = crate::state::profile::span("offers_abilities_targets");
                if !self.subject_target_groups_have_completion(subject) {
                    continue;
                }
                drop(span_targets);
                let _span_payment = crate::state::profile::span("offers_abilities_payment");
                let auto_payment_sources = if variable_cost {
                    self.payable_variable_range(viewer, subject)
                        .is_ok_and(|range| range.is_some())
                        .then(Vec::new)
                } else {
                    let Some(options) =
                        self.requirements_options_with_static_modifiers(subject, &choices)
                    else {
                        continue;
                    };
                    options
                        .into_iter()
                        .find_map(|(requirements, _)| {
                            if projection.needs_host_payment_plan() {
                                self.auto_pay_plan_for_subject_with_selected(
                                    viewer,
                                    subject,
                                    &requirements,
                                    &[],
                                )
                            } else {
                                // Recipient offers need a legality witness;
                                // the recipient ranks its own payments.
                                self.subject_has_plan(viewer, subject, &requirements)
                                    .then(Vec::new)
                            }
                        })
                        .or_else(|| {
                            self.phyrexian_life_payment_plan(
                                viewer,
                                activation,
                                &choices,
                                &[],
                                &[],
                                &[],
                            )
                            .map(|(plan, _)| plan)
                        })
                        .or_else(|| {
                            // Announcement precedes target selection. A legal
                            // target-dependent reduction can make the chosen
                            // cost payable even when the unchosen cost is not.
                            (self.may_have_targeted_cost_reduction(subject)
                                && self.has_legal_targeted_cost_reduction(
                                    subject,
                                    &self.legal_target_groups_for_subject(subject),
                                ))
                            .then(Vec::new)
                        })
                        .map(|plan| {
                            plan.into_iter()
                                .map(|activation| projection.handle(activation.source))
                                .collect()
                        })
                };
                if auto_payment_sources.is_none() {
                    continue;
                }
                // Check the full choice domain before issuing either the generic
                // announcement or a mana selection. Keep the ordered amounts
                // alongside their indices for all of this ability's labels.
                let mana_choices = if ability
                    .activation
                    .as_ref()
                    .is_some_and(|cost| cost.is_mana_ability)
                {
                    let Ok(picks) =
                        self.effective_mana_picks(viewer, source, ability_ordinal, ability, false)
                    else {
                        continue;
                    };
                    Some(picks)
                } else {
                    None
                };
                // Action labels have no recipient-side text recipe yet. Keep the
                // existing typed renderer for human offers; only search may
                // omit them. Permanent/stack prose still uses client recipes.
                let label = if projection.is_search() {
                    String::new()
                } else if let Some(vizier_content_magic::RoomUnlock::Door(door)) =
                    vizier_content_magic::room_unlock_selection(self.pack.catalog(), ability.id)
                {
                    format!(
                        "Unlock {} door",
                        match door {
                            vizier_content_magic::RoomDoor::Left => "left",
                            vizier_content_magic::RoomDoor::Right => "right",
                        }
                    )
                } else {
                    self.project_activation_label(source, &current, ability.id, ability_ordinal)
                };
                builder.push(
                    VisibleActionKind::ActivateAbility,
                    Some(projection.handle(source)),
                    &label,
                );
                let offer = builder.offers.last_mut().expect("inserted offer");
                offer.ability_ordinal = Some(ability_ordinal);
                offer.ability_definition = Some(ability.id);
                offer.auto_payment_sources = auto_payment_sources.unwrap_or_default();
                // Mana abilities with announcement costs still accept an
                // explicit color. Expose those exact producer-owned choices
                // alongside the interactive activation, without treating a
                // payment search cutoff as absence of this capability.
                if let Some(picks) = mana_choices {
                    let default_pick = picks.values.is_empty().then_some(None);
                    let choices = picks.values.into_iter().map(Some).chain(default_pick);
                    let source_handle = projection.handle(source);
                    for mana in choices {
                        if builder.offers.iter().any(|offer| {
                            offer.kind == VisibleActionKind::ActivateManaAbility
                                && offer.source == Some(source_handle)
                                && offer.ability_ordinal == Some(ability_ordinal)
                                && offer.mana_kind == mana
                        }) {
                            continue;
                        }
                        let Some(label) = activation_mana_label(mana, picks.amounts.as_deref())
                        else {
                            continue;
                        };
                        builder.push(
                            VisibleActionKind::ActivateManaAbility,
                            Some(projection.handle(source)),
                            &label,
                        );
                        let offer = builder.offers.last_mut().expect("inserted offer");
                        offer.ability_ordinal = Some(ability_ordinal);
                        offer.ability_definition = Some(ability.id);
                        offer.mana_kind = mana;
                    }
                }
            }
        }
    }

    pub(super) fn project_declaration_action(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        builder: &mut OfferBuilder,
    ) {
        use crate::state::{CombatStage, StepKind};
        if !matches!(self.active_flow().priority, PriorityState::Unavailable) {
            return;
        }
        let Some(combat) = &self.active_flow().combat else {
            return;
        };
        if self.active_player() == Some(viewer)
            && self.active_flow().turn.step == Some(StepKind::DeclareAttackers)
            && combat.stage == CombatStage::Beginning
        {
            let vanilla_combat = self.rules_query().has_vanilla_combat_battlefield();
            let candidates = self
                .creatures()
                .into_iter()
                .filter(|object| self.can_attack(*object, viewer))
                .map(|object| projection.handle(object))
                .collect();
            builder.push_selection(
                VisibleActionKind::DeclareAttackers,
                "Declare attackers",
                candidates,
                combat.defending_players.clone(),
            );
            if !vanilla_combat {
                builder
                    .offers
                    .last_mut()
                    .expect("inserted offer")
                    .banding_candidates = self
                    .creatures()
                    .into_iter()
                    .filter(|object| {
                        self.can_attack(*object, viewer)
                            && (self.object_has_keyword(*object, "Banding")
                                || self.object_has_bands_with_other(*object))
                    })
                    .map(|object| projection.handle(object))
                    .collect();
            }
        } else if self.active_flow().turn.step == Some(StepKind::DeclareBlockers)
            && combat.stage == CombatStage::AttackersDeclared
            && let covered = self.blocks_declarable_by(combat, viewer)
            && !covered.is_empty()
        {
            // A player declares only the blocks that are theirs to declare.
            let candidates = self
                .creatures()
                .into_iter()
                .filter(|object| {
                    combat.attackers.iter().any(|attack| {
                        covered.contains(&attack.defending_player)
                            && self.can_block(*object, attack.defending_player)
                    })
                })
                .map(|object| projection.handle(object))
                .collect();
            builder.push_selection(
                VisibleActionKind::DeclareBlockers,
                "Declare blockers",
                candidates,
                Vec::new(),
            );
        } else if matches!(
            self.active_flow().turn.step,
            Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage)
        ) && combat.stage == CombatStage::Damage
            && let Ok(sources) = self.remaining_combat_damage_sources(combat, viewer)
            && !sources.is_empty()
        {
            for source in sources {
                let (recipients, players) = self.combat_damage_recipients(combat, source);
                builder.push_selection(
                    VisibleActionKind::AssignCombatDamage,
                    "Assign combat damage",
                    recipients
                        .into_iter()
                        .map(|recipient| projection.handle(recipient))
                        .collect(),
                    players,
                );
                builder.offers.last_mut().expect("inserted offer").source =
                    Some(projection.handle(source));
                builder
                    .offers
                    .last_mut()
                    .expect("inserted offer")
                    .damage_defaults = self.suggested_combat_damage(combat, source, projection);
            }
        }
    }

    /// Whether this player may take a sorcery-speed action right now: their
    /// own main phase, between steps, with an empty stack.
    ///
    /// This is only the timing half. Playing a land also consumes the one land
    /// drop a turn allows, which is a separate limit and must not restrict
    /// anything else that shares the timing.
    pub(crate) fn sorcery_timing(&self, viewer: PlayerId) -> bool {
        let turn = &self.active_flow().turn;
        self.active_player() == Some(viewer)
            && matches!(
                turn.phase,
                PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
            )
            && turn.step.is_none()
            && self.stack_objects().is_empty()
    }

    #[cfg(test)]
    pub(crate) fn can_offer_land(
        &self,
        viewer: PlayerId,
        definition: vizier_content_magic::CardDefId,
    ) -> bool {
        self.prohibited_original_expansions()
            .is_ok_and(|prohibited| self.can_offer_land_with(viewer, definition, &prohibited))
    }

    fn can_offer_land_with(
        &self,
        viewer: PlayerId,
        definition: vizier_content_magic::CardDefId,
        prohibited: &[vizier_content_magic::ExpansionCode],
    ) -> bool {
        self.sorcery_timing(viewer)
            && self.land_play_allowed(viewer)
            && self
                .original_expansion_action_allowed_with(definition, prohibited)
                .unwrap_or(false)
    }

    #[cfg(test)]
    pub(crate) fn can_offer_cast(&self, viewer: PlayerId, object: ObjectId) -> bool {
        self.prohibited_original_expansions()
            .is_ok_and(|prohibited| {
                self.can_offer_cast_with(
                    viewer,
                    object,
                    &prohibited,
                    self.stack_all_plain_hand_spells(),
                )
            })
    }

    fn can_offer_cast_with(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        prohibited: &[vizier_content_magic::ExpansionCode],
        plain_stack: bool,
    ) -> bool {
        if plain_stack
            && let Some(fast) = self.can_offer_plain_hand_spell_with(viewer, object, prohibited)
        {
            if crate::state::verifying_memos() {
                let slow = self.can_offer_cast_form_with(viewer, object, prohibited)
                    || super::super::sneak::can_offer(self, viewer, object, prohibited)
                    || super::super::bestow::can_offer(self, viewer, object, prohibited)
                    || super::super::mutate::can_offer(self, viewer, object, prohibited)
                    || super::super::adventure_layout::can_offer_adventure_spell(
                        self, viewer, object, prohibited,
                    )
                    || self.can_offer_split_spell(viewer, object, prohibited);
                assert_eq!(
                    fast, slow,
                    "fast plain hand spell offer disagreed with full evaluation for {object:?}"
                );
            }
            return fast;
        }
        self.can_offer_cast_form_with(viewer, object, prohibited)
            || super::super::sneak::can_offer(self, viewer, object, prohibited)
            || super::super::bestow::can_offer(self, viewer, object, prohibited)
            || super::super::mutate::can_offer(self, viewer, object, prohibited)
            || super::super::adventure_layout::can_offer_adventure_spell(
                self, viewer, object, prohibited,
            )
            || self.can_offer_split_spell(viewer, object, prohibited)
    }

    fn can_offer_plain_hand_spell_with(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        prohibited: &[vizier_content_magic::ExpansionCode],
    ) -> Option<bool> {
        use crate::state::{Color, ManaRequirement};
        use vizier_content_magic::{ManaKind, ManaSymbol};

        if self.in_flight.is_some() {
            return None;
        }
        let info = self.plain_hand_spell_info(Some(viewer), object)?;
        if !info.has_fixed_mana_cost
            || self
                .pack
                .get(info.card)
                .is_none_or(|card| !card.casting_restrictions.is_empty())
        {
            return None;
        }
        if !prohibited.is_empty()
            && !self
                .original_expansion_action_allowed_with(info.card, prohibited)
                .unwrap_or(false)
        {
            return Some(false);
        }
        let instant_speed = self.pack.can_cast_at_instant_speed(info.card);
        if !instant_speed && !self.sorcery_timing(viewer) {
            return Some(false);
        }
        let face = self.pack.default_face(info.card)?;
        let cost = self.pack.catalog().cost(face.mana_cost)?;
        let mut requirements = Vec::with_capacity(cost.symbols.len());
        for sym in &cost.symbols {
            match *sym {
                ManaSymbol::Generic(n) => {
                    if n > 0 {
                        requirements.push(ManaRequirement::Generic(i64::from(n).into()));
                    }
                }
                ManaSymbol::Kind(kind) => {
                    let req = match kind {
                        ManaKind::White => ManaRequirement::Colored(Color::White, 1_i64.into()),
                        ManaKind::Blue => ManaRequirement::Colored(Color::Blue, 1_i64.into()),
                        ManaKind::Black => ManaRequirement::Colored(Color::Black, 1_i64.into()),
                        ManaKind::Red => ManaRequirement::Colored(Color::Red, 1_i64.into()),
                        ManaKind::Green => ManaRequirement::Colored(Color::Green, 1_i64.into()),
                        ManaKind::Colorless => ManaRequirement::Colorless(1_i64.into()),
                    };
                    requirements.push(req);
                }
                ManaSymbol::Variable
                | ManaSymbol::Snow
                | ManaSymbol::Hybrid(..)
                | ManaSymbol::Phyrexian(_)
                | ManaSymbol::GenericHybrid(..)
                | ManaSymbol::PhyrexianHybrid(..) => return None,
            }
        }
        let player = self.player(viewer)?;
        let subject = crate::game::in_flight::InFlightSubject::Cast(object);
        let payable = super::super::mana::spend_mana(
            &player.mana,
            &requirements,
            &self.mana_spend_kind_for_subject(subject),
            &self.mana_spend_permissions_for_subject(viewer, subject),
            self.unlimited_mana_for(viewer),
        )
        .is_some()
            || self.subject_has_plan(viewer, subject, &requirements);
        if !payable {
            return Some(false);
        }
        if info.has_spell_targets {
            Some(self.subject_target_groups_have_completion(subject))
        } else {
            Some(true)
        }
    }

    pub(in crate::game) fn can_offer_cast_form_with(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        prohibited: &[vizier_content_magic::ExpansionCode],
    ) -> bool {
        self.can_offer_cast_subject_with(viewer, object, prohibited, false)
    }

    fn disturb_requires_back_face(&self, viewer: PlayerId, object: ObjectId) -> bool {
        super::super::disturb::can_cast(self, object, viewer)
            && !super::super::escape::can_cast(self, object, viewer)
            && !super::super::flashback::can_cast(self, object, viewer)
            && !super::super::graveyard_power_cast::can_cast(self, object, viewer)
            && !super::super::blitz::graveyard_allowed(self, object, viewer)
            && !super::super::jump_start::can_cast(self, object, viewer)
            && !super::super::graveyard_discard::can_cast(self, object, viewer)
            && !super::super::retrace::can_cast(self, object, viewer)
            && !super::super::warp::graveyard_allowed(self, object, viewer)
            && !super::super::mutate::definition(self.rules_query(), object)
                .is_some_and(|value| value.from_graveyard)
    }

    pub(in crate::game) fn can_offer_cast_subject_with(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        prohibited: &[vizier_content_magic::ExpansionCode],
        back: bool,
    ) -> bool {
        if super::super::commander_cast::blocks_cast(self, viewer, object)
            || super::super::exile_play_permission::withholds_face(self, viewer, object, back)
        {
            return false;
        }
        let Some(definition) = self.card_definition(object) else {
            return false;
        };
        if !super::super::aftermath::selected_allowed(self, object, viewer)
            || !super::super::fuse::selected_allowed(self, object, viewer)
        {
            return false;
        }
        // An offer of a resolving instruction permits a cast from any zone.
        let offered =
            super::super::resolution_evaluation::draw_cast::cast_context(self, object, viewer)
                .is_some();
        if !offered
            && self.object_in_player_region(object, ZoneKind::Graveyard, viewer)
            && !graveyard_cast_allowed(self, object, viewer)
            && !super::super::play_grant::may_cast(self, viewer, object, back)
            && !super::super::graveyard_spell_permission::can_start(
                self,
                viewer,
                object,
                back,
                &crate::state::StackChoices::default(),
            )
        {
            return false;
        }
        let span_restrictions = crate::state::profile::span("offers_cast_restrictions");
        if !self.card_casting_restrictions_allow(viewer, definition, Some(object)) {
            return false;
        }
        if !self
            .original_expansion_action_allowed_with(definition, prohibited)
            .unwrap_or(false)
        {
            return false;
        }
        drop(span_restrictions);
        if !offered
            && self.object_in_player_region(object, ZoneKind::Library, viewer)
            && !super::super::library_top_permission::can_cast(self, viewer, object, back)
        {
            return false;
        }
        // The offer must agree with the rule `begin_cast` enforces, or the
        // client shows a cast the server will refuse.

        if back && !self.can_offer_back_cast(viewer, object, definition) {
            return false;
        }
        if !back && self.disturb_requires_back_face(viewer, object) {
            return false;
        }
        let selected_back = back.then(|| self.pack.cast_back_face(definition)).flatten();
        if back && selected_back.is_none() {
            return false;
        }
        let instant_speed = self.selected_cast_is_instant(object, definition, selected_back);
        if !super::super::sneak::selected(self, object)
            && !instant_speed
            && !offered
            && !super::super::additional_cost::behold::can_offer_flash(self, viewer, object)
            && !super::super::paid_flash::available(self, object, back)
            && !super::super::emerge::offering::permits_instant_speed(self, object, viewer)
            && !self.sorcery_timing(viewer)
            && !self.flash_permitted(viewer, object, selected_back)
            && (back || !self.has_target_flash(definition))
        {
            return false;
        }
        let subject = if back {
            crate::game::in_flight::InFlightSubject::CastBack(object)
        } else {
            crate::game::in_flight::InFlightSubject::Cast(object)
        };
        if (super::super::casting_form::cost_id(self, subject).is_some()
            || super::super::casting_branch::has_cost(self, subject)
            || super::super::spree::has_cost(self, subject))
            && !self.in_flight.as_ref().is_some_and(|cursor| {
                cursor.subject == subject
                    && matches!(
                        cursor.stage,
                        crate::game::in_flight::InFlightStage::Payment(_)
                    )
            })
        {
            if super::super::spree::has_cost(self, subject) {
                return super::super::spree_offer::can_offer(self, viewer, subject, prohibited);
            }
            return super::super::casting_form_offer::can_offer(self, viewer, subject, prohibited);
        }
        let default_choices = crate::state::StackChoices::default();
        let choices = self
            .cast_payment_choices(subject)
            .unwrap_or(&default_choices);
        let payable = if !self.subject_has_variable_cost(subject)
            && !self.additional_costs_have_completion(viewer, subject, choices)
        {
            if self.cast_payment_choices(subject).is_some() {
                return false;
            }
            let options = super::super::offered_cost::graveyard_options(self, subject, viewer);
            if options.is_empty() || !self.can_pay_one_of(viewer, subject, options) {
                return false;
            }
            true
        } else if self.subject_has_variable_cost(subject) {
            // An alternative cost need not hold the X of the mana cost (a
            // card exiled from the hand states it, rule 107.3a).
            self.payable_variable_range(viewer, subject)
                .is_ok_and(|range| range.is_some())
                || self.can_pay_one_of(viewer, subject, {
                    let mut options =
                        super::super::surge::offer_options(self, subject, object, viewer);
                    // The X of a cast for an offered cost is zero (rule 107.3b).
                    options.extend(super::super::offered_cost::offer_options(
                        self, subject, viewer,
                    ));
                    options
                })
        } else {
            let mut options = self
                .spell_payment_options_with_static_modifiers(
                    subject,
                    &self.preflight_additional_cost_choices(viewer, subject, choices),
                )
                .unwrap_or_default();
            if !back && super::super::blitz::can_elect(self, object, viewer) {
                options.extend(
                    self.spell_payment_options_with_static_modifiers(
                        subject,
                        &super::super::blitz::minimum_choices(self, object),
                    )
                    .unwrap_or_default(),
                );
            }
            options.extend(super::super::web_slinging::offer_options(
                self, subject, object, viewer,
            ));
            options.extend(super::super::offered_cost::offer_options(
                self, subject, viewer,
            ));
            options.extend(super::super::surge::offer_options(
                self, subject, object, viewer,
            ));
            options.extend(super::super::freerunning::offer_options(
                self, subject, object, viewer,
            ));
            options.extend(super::super::prowl::offer_options(
                self, subject, object, viewer,
            ));
            options.extend(super::super::spectacle::offer_options(
                self, subject, object, viewer,
            ));
            let elections = [
                (
                    !back && super::super::dash::can_elect(self, object, viewer),
                    crate::state::StackChoices {
                        dashed: crate::state::DashCost::Paid,
                        ..Default::default()
                    },
                ),
                (
                    !back && super::super::warp::can_elect(self, object, viewer),
                    crate::state::StackChoices {
                        warped: crate::state::WarpCost::Paid,
                        dashed: crate::state::DashCost::Unpaid,
                        freerunning: crate::state::FreerunningCost::Unpaid,
                        prowl: crate::state::ProwlCost::Unpaid,
                        spectacle: crate::state::SpectacleCost::Unpaid,
                        ..Default::default()
                    },
                ),
                (
                    !back && super::super::evoke::can_elect(self, object, viewer),
                    crate::state::StackChoices {
                        evoked: true,
                        ..Default::default()
                    },
                ),
            ];
            for (_, choices) in elections.iter().filter(|(elected, _)| *elected) {
                options.extend(
                    self.spell_payment_options_with_static_modifiers(subject, choices)
                        .unwrap_or_default(),
                );
            }
            self.can_pay_one_of(viewer, subject, options)
        };
        (payable
            || super::super::cost_tapped_target::can_offer(self, viewer, subject, choices)
            || super::super::emerge::has_payable_election(self, viewer, subject)
            || super::super::graveyard_power_cast::has_payable_election(
                self, viewer, subject, choices,
            )
            || super::super::bargain::has_payable_election(self, viewer, subject, choices)
            || (self.may_have_targeted_cost_reduction(subject)
                && self.has_legal_targeted_cost_reduction(
                    subject,
                    &self.legal_target_groups_for_subject(subject),
                )))
            && if let Some(completion) = super::super::teamwork_announcement::target_completion(
                self, viewer, subject, choices,
            )
            .or_else(|| self.gift_cast_has_target_completion(viewer, subject, choices))
            {
                completion
            } else if self
                .ability_for_subject(subject)
                .and_then(vizier_content_magic::AbilityDefinition::announcement_mode_choice)
                .is_some()
            {
                self.modal_ability_has_completion(subject)
            } else {
                self.subject_target_groups_have_completion(subject)
            }
    }

    /// Whether the viewer can pay one of the mana and life prices.
    fn can_pay_one_of(
        &self,
        viewer: PlayerId,
        subject: crate::game::in_flight::InFlightSubject,
        options: Vec<(
            Vec<crate::state::ManaRequirement>,
            super::super::cost_increase::AppliedStaticCostModifiers,
            u32,
        )>,
    ) -> bool {
        let Some(player) = self.player(viewer) else {
            return false;
        };
        let permissions = self.mana_spend_permissions_for_subject(viewer, subject);
        options.into_iter().any(|(requirements, _, life)| {
            if !self.can_pay_subject_life(viewer, u64::from(life), subject) {
                return false;
            }
            super::super::mana::spend_mana(
                &player.mana,
                &requirements,
                &self.mana_spend_kind_for_subject(subject),
                &permissions,
                self.unlimited_mana_for(viewer),
            )
            .is_some()
                || self.subject_has_plan(viewer, subject, &requirements)
                || self.can_pay_with_special_sources(viewer, subject, &requirements)
                || super::super::payment::assist::could_pay(self, viewer, subject, &requirements)
        })
    }

    pub(in crate::game) fn selected_cast_is_instant(
        &self,
        object: ObjectId,
        definition: vizier_content_magic::CardDefId,
        selected_back: Option<vizier_content_magic::FaceDefId>,
    ) -> bool {
        if let Some(face) =
            selected_back.or_else(|| super::super::prepared::cast_face(self.rules_query(), object))
        {
            self.pack.can_cast_face_at_instant_speed(face)
        } else if self.chose_adventure_face(object) {
            super::super::adventure_layout::is_instant_face(&self.pack, definition)
        } else if self.pack.split_halves(definition).is_some() {
            self.selected_spell_face(object)
                .is_some_and(|face| self.pack.split_half_is_instant(face))
        } else {
            self.pack.can_cast_at_instant_speed(definition)
        }
    }

    fn can_offer_back_cast(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        definition: vizier_content_magic::CardDefId,
    ) -> bool {
        self.pack.modal_back_face(definition).is_some()
            || vizier_content_magic::prototype_face(self.pack.catalog(), definition).is_some()
            || super::super::disturb::can_cast(self, object, viewer)
            || super::super::converted_cast::can_elect(self, object, viewer)
            // A defeated Siege offers its own back face.
            || self.pack.is_battle_card(definition)
                && super::super::resolution_evaluation::draw_cast::casts_transformed(self)
    }

    fn cast_payment_choices(
        &self,
        subject: crate::game::in_flight::InFlightSubject,
    ) -> Option<&crate::state::StackChoices> {
        self.in_flight
            .as_ref()
            .filter(|cursor| cursor.subject == subject)
            .and_then(|cursor| match &cursor.stage {
                crate::game::in_flight::InFlightStage::Payment(choices) => Some(choices),
                crate::game::in_flight::InFlightStage::ValueChoice { .. }
                | crate::game::in_flight::InFlightStage::CoinFlipDecision { .. }
                | crate::game::in_flight::InFlightStage::TriggerOrder { .. }
                | crate::game::in_flight::InFlightStage::Modes { .. }
                | crate::game::in_flight::InFlightStage::Variables { .. }
                | crate::game::in_flight::InFlightStage::Targets { .. }
                | crate::game::in_flight::InFlightStage::ObjectChoice { .. }
                | crate::game::in_flight::InFlightStage::PlayerChoice { .. }
                | crate::game::in_flight::InFlightStage::TapStateChoice { .. }
                | crate::game::in_flight::InFlightStage::TextWordChoice { .. }
                | crate::game::in_flight::InFlightStage::ManaAbilityChoice { .. }
                | crate::game::in_flight::InFlightStage::DamageOrder { .. }
                | crate::game::in_flight::InFlightStage::ReplacementChoice { .. }
                | crate::game::in_flight::InFlightStage::ObjectGroupChoice { .. }
                | crate::game::in_flight::InFlightStage::ProliferateChoice { .. }
                | crate::game::in_flight::InFlightStage::VentureChoice { .. }
                | crate::game::in_flight::InFlightStage::ComponentChoice { .. }
                | crate::game::in_flight::InFlightStage::DiscardPlacementChoice { .. }
                | crate::game::in_flight::InFlightStage::EntryValues(_) => None,
            })
    }

    pub(in crate::game) fn card_casting_restrictions_allow(
        &self,
        player: PlayerId,
        definition: vizier_content_magic::CardDefId,
        card: Option<ObjectId>,
    ) -> bool {
        self.casting_restrictions_allow_any_face(player, definition)
            && self.legendary_spell_allowed(player, definition)
            && self
                .described_card_allowed(player, definition, card)
                .unwrap_or(false)
    }

    /// A player casts a legendary instant or sorcery spell only while they
    /// control a legendary creature or planeswalker (rule 205.4e). The type
    /// line states the restriction. Only such a spell reads the battlefield,
    /// and the work is linear in the permanents.
    fn legendary_spell_allowed(
        &self,
        player: PlayerId,
        definition: vizier_content_magic::CardDefId,
    ) -> bool {
        if !self.pack.has_supertype(definition, "Legendary")
            || !(self.pack.is_card_type(definition, "Instant")
                || self.pack.is_card_type(definition, "Sorcery"))
        {
            return true;
        }
        let registries = &self.pack.catalog().registries;
        let Some(legendary) = registries.supertypes.id_for("Legendary") else {
            return true;
        };
        let bearers = [
            registries.card_types.id_for("Creature"),
            registries.card_types.id_for("Planeswalker"),
        ];
        crate::game::query::active_permanents(&self.state, false).any(|object| {
            self.current_characteristics_shared(object)
                .is_ok_and(|current| {
                    current.controller == Some(player)
                        && current.type_line.supertypes.contains(&legendary)
                        && bearers
                            .iter()
                            .flatten()
                            .any(|kind| current.type_line.card_types.contains(kind))
                })
        })
    }

    /// Every restriction except the described spell prohibitions, which a
    /// face-down spell answers for itself (rule 601.3e).
    pub(in crate::game) fn casting_restrictions_allow_any_face(
        &self,
        player: PlayerId,
        definition: vizier_content_magic::CardDefId,
    ) -> bool {
        if !super::super::spell_casting_prohibition::allowed(self.rules_query())
            || !super::super::spell_casting_prohibition::within_spell_limit(self, player)
            || self.split_second_on_stack().unwrap_or(true)
        {
            return false;
        }
        let turn_windows = [
            (
                CardCastingRestriction::DeclareBlockersStep,
                &[TurnWindow::DeclareBlockersStep][..],
            ),
            (
                CardCastingRestriction::CombatBeforeBlockers,
                &[TurnWindow::Combat, TurnWindow::BeforeBlockersDeclared][..],
            ),
            (
                CardCastingRestriction::BeforeCombatDamage,
                &[TurnWindow::BeforeCombatDamage][..],
            ),
        ]
        .into_iter()
        .filter(|(restriction, _)| self.pack.has_casting_restriction(definition, *restriction))
        .all(|(_, windows)| {
            windows.iter().all(|window| {
                super::super::turn_window::is_open(&self.rules_query(), *window, player)
            })
        });
        let no_named_permanent = !self.pack.has_casting_restriction(
            definition,
            CardCastingRestriction::NoPermanentNamedOnBattlefield,
        ) || self.pack.get(definition).is_some_and(|card| {
            self.objects_in(self.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .all(|object| {
                    self.current_characteristics_shared(object)
                        .is_ok_and(|characteristics| characteristics.name != card.name)
                })
        });
        let controller_spell_casting = !self.pack.is_card_type(definition, "Creature")
            || self.controller_may_cast_creature_spell(player);
        let opponents_turn_casting = self.opponents_turn_cast_allowed(player).unwrap_or(false)
            && self
                .bounded_opponent_spell_allowed(player, definition)
                .unwrap_or(false);
        turn_windows
            && no_named_permanent
            && controller_spell_casting
            && opponents_turn_casting
            && self.cast_conditions_allow(player, definition)
    }

    /// Every "cast this spell only" condition of the card accepts the player
    /// who would cast it (rules 601.3 and 601.3a). The work is the face's
    /// abilities and each condition's verified bound.
    fn cast_conditions_allow(
        &self,
        player: PlayerId,
        definition: vizier_content_magic::CardDefId,
    ) -> bool {
        self.pack.default_face(definition).is_none_or(|face| {
            face.abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
                .filter_map(|ability| self.pack.ability_cast_condition(ability))
                .all(|condition| {
                    matches!(
                        super::super::condition_program::holds_for_player(
                            self.rules_query(),
                            condition,
                            player,
                        ),
                        Ok(true)
                    )
                })
        })
    }

    pub(in crate::game) fn before_attackers_window(&self) -> bool {
        super::super::turn_window::before_attackers(&self.rules_query())
    }

    pub(in crate::game) fn opponent_turn_before_attackers(&self, player: PlayerId) -> bool {
        self.active_player().is_some_and(|active| {
            self.legal_defenders(player).contains(&active) && self.before_attackers_window()
        })
    }

    pub(super) fn can_offer_mana_source(&self, viewer: PlayerId, object: ObjectId) -> bool {
        let _span = crate::state::profile::span("mana_can_offer");
        let Some(state) = self.rules_query().object(object) else {
            return false;
        };
        // The available-ability owner checks tapping and summoning sickness
        // against each ability's cost. A sacrifice ability can use a tapped
        // permanent; source state alone must not hide that legal activation.
        let held = match &state.role {
            ObjectRole::Permanent(value) => {
                !value.phased_out
                    && (self.controller(object) == Some(viewer)
                        || (!self.state.effects().is_empty()
                            && self.effective_mana_ability_definitions(object).iter().any(
                                |ability| {
                                    self.rules_query()
                                        .other_mana_permission(viewer, object, ability)
                                        .is_some()
                                },
                            )))
            }
            // A card's mana ability can function outside the battlefield; the
            // available abilities name its zone.
            ObjectRole::ZoneCard => self.owner(object) == Some(viewer),
            ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        };
        held && !self.effective_mana_ability_definitions(object).is_empty()
    }
}

/// A graveyard card some casting or play permission lets the viewer use.
fn graveyard_play_allowed(engine: &MagicEngine, object: ObjectId, viewer: PlayerId) -> bool {
    if !crate::state::verifying_memos()
        && engine.rules_query().has_static_free_battlefield()
        && engine.state.active_object(object).is_some_and(|state| {
            state
                .designations
                .iter()
                .all(|d| engine.characteristic_rules.history_only(d.kind))
                && state.representation.card_like().is_some_and(|card| {
                    card.copy.is_none()
                        && card.face.face_down.is_none()
                        && matches!(
                            &card.substrate,
                            crate::state::CardSubstrate::Components {
                                definition,
                                arrangement: crate::state::ComponentArrangement::Single { .. },
                                ..
                            } if engine.pack.face_spell_info(card.face.face).is_some_and(|info| {
                                info.card == *definition
                                    && (info.is_plain_hand_spell || info.is_plain_land)
                            })
                        )
                })
        })
    {
        return false;
    }
    crate::game::graveyard_land_play::allows(engine, viewer, object)
        || graveyard_cast_allowed(engine, object, viewer)
        || crate::game::play_grant::names(engine, viewer, object)
        // A permission can allow the Adventure face alone (rule 715.3a).
        || crate::game::adventure_layout::is_granted_adventure(engine, object, viewer)
        || [false, true].into_iter().any(|back| {
            crate::game::graveyard_spell_permission::can_start(
                engine,
                viewer,
                object,
                back,
                &crate::state::StackChoices::default(),
            )
        })
}

fn graveyard_cast_allowed(engine: &MagicEngine, object: ObjectId, viewer: PlayerId) -> bool {
    crate::game::blitz::graveyard_allowed(engine, object, viewer)
        || crate::game::warp::graveyard_allowed(engine, object, viewer)
        || crate::game::escape::can_cast(engine, object, viewer)
        || crate::game::disturb::can_cast(engine, object, viewer)
        || crate::game::flashback::can_cast(engine, object, viewer)
        || crate::game::graveyard_power_cast::can_cast(engine, object, viewer)
        || crate::game::jump_start::can_cast(engine, object, viewer)
        || crate::game::graveyard_discard::can_cast(engine, object, viewer)
        || crate::game::retrace::can_cast(engine, object, viewer)
        || crate::game::mayhem::can_play(engine, object, viewer)
        || crate::game::aftermath::can_cast(engine, object, viewer)
        || crate::game::mutate::definition(engine.rules_query(), object)
            .is_some_and(|value| value.from_graveyard)
}

/// The viewer's emblems: their abilities function in the command zone (rule
/// 114.4). Work is linear in the command zone.
fn emblem_sources(
    engine: &crate::game::MagicEngine,
    viewer: PlayerId,
) -> Vec<vizier_core::ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Command, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.state.active_object(*object).is_some_and(|state| {
                matches!(state.role, crate::state::ObjectRole::Emblem { controller }
                    if controller == viewer)
            })
        })
        .collect()
}

fn activation_mana_label(
    mana: Option<crate::state::ManaPick>,
    amounts: Option<&[i64]>,
) -> Option<std::borrow::Cow<'static, str>> {
    use crate::state::ManaPick;
    use std::borrow::Cow;
    Some(match mana {
        Some(ManaPick::Combination(combination)) => Cow::Owned(combination_label(combination)),
        Some(ManaPick::Replacement { kind, amount_index }) => {
            let amount = *amounts?.get(usize::from(amount_index))?;
            Cow::Owned(format!("Add {}", mana_output_label(kind, amount)))
        }
        Some(ManaPick::Kind(kind)) => Cow::Borrowed(mana_add_label(kind)),
        None => Cow::Borrowed("Activate mana ability"),
    })
}
