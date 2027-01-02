#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use vizier_content_magic::PermanentType;
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::DamageAffected;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::query::ScopedCharacteristicQuery;
use super::viewer::IdentityBoundary;
use super::{
    ActionOffer, MagicEngine, MagicView, ProjectionPurpose, TargetGroupRequest, ViewerProjection,
    VisibleActionKind, VisibleAttacker, VisibleBasicLandTypeDecision, VisibleBlocker, VisibleCard,
    VisibleCombat, VisibleComponentCandidate, VisibleComponentDecision, VisibleCounter,
    VisibleDamageInterceptionOption, VisibleDamageOrderDecision, VisibleDamageShare,
    VisibleDiscardPlacementDecision, VisibleFloatingManaOffer, VisibleMagicPlayer,
    VisibleManaAbilityDecision, VisibleManaPaymentDecision, VisibleManaSourceOffer,
    VisibleModeDecision, VisibleObjectChoiceDecision, VisiblePermanent, VisiblePermanentDetail,
    VisiblePriorityContext, VisibleReplacementDecision, VisibleReplacementOption,
    VisibleSacrificeOffer, VisibleStackObject, VisibleTapStateDecision, VisibleTarget,
    VisibleTargetDecision, VisibleTerminal, VisibleTextWordDecision, VisibleTurn, VisibleVariable,
    VisibleVariableDecision, VisibleZone,
};
use crate::state::{
    CharacteristicError, CurrentCharacteristics, ExecutionState, MatchStatus, ObjectRole,
    PhaseKind, PriorityState, RegionOrder, RegionScope, TargetRef, VisibilityPolicy, WinLossDraw,
    ZoneKind,
};

#[path = "projection_priority_cause.rs"]
mod priority_cause;

#[path = "projection_analysis.rs"]
mod analysis;
#[path = "projection_foretell.rs"]
mod foretell;
#[path = "projection_mana.rs"]
mod mana;
use mana::mana_output_label;
pub(super) use mana::{combination_label, mana_add_label};
pub(in crate::game) use mana::{project_mana, project_requirement};
#[path = "projection_mode.rs"]
mod mode;
#[path = "projection_morph.rs"]
mod morph;
#[path = "projection_subject.rs"]
mod subject;

#[path = "projection_object_choice_progress.rs"]
mod object_choice_progress;
#[path = "projection_payment.rs"]
mod payment;
#[path = "projection_plot.rs"]
mod plot;
#[path = "projection_suspend.rs"]
mod suspend;

#[path = "projection_simulation_setup.rs"]
mod simulation_setup;

#[path = "projection_simulation.rs"]
pub(in crate::game) mod simulation;
#[path = "projection_simulation_ability.rs"]
mod simulation_ability;
#[path = "projection_simulation_cleanup.rs"]
mod simulation_cleanup;
#[path = "projection_simulation_combat.rs"]
mod simulation_combat;
#[path = "projection_simulation_knowledge.rs"]
mod simulation_knowledge;
#[path = "projection_simulation_opening.rs"]
mod simulation_opening;
#[path = "projection_simulation_past.rs"]
mod simulation_past;
#[path = "projection_simulation_past_spells.rs"]
mod simulation_past_spells;
#[path = "projection_simulation_payment.rs"]
mod simulation_payment;
#[path = "projection_simulation_target_roles.rs"]
mod simulation_target_roles;

#[path = "projection_action_preview.rs"]
mod action_preview;
#[path = "projection_actions.rs"]
mod actions;
#[path = "projection_offer_builder.rs"]
mod offer_builder;
use offer_builder::{OfferBuilder, priority_grant};
#[path = "projection_attached_restriction_ignore.rs"]
mod restriction_ignore;
#[path = "projection_stack.rs"]
mod stack;
#[path = "projection_rules_text_provenance.rs"]
mod text_provenance;
pub(in crate::game) use text_provenance::rules_text_provenance;
#[path = "projection_trigger_order.rs"]
mod trigger_order;
#[path = "projection_zones.rs"]
mod zones;
pub(in crate::game) use zones::{
    library_position_visible_by_policy, offered_cards_inspection, project_substitution,
};

#[path = "projection_knowledge.rs"]
mod knowledge;
#[path = "projection_object_group.rs"]
mod object_group;
#[path = "projection_players.rs"]
mod players;
#[path = "projection_proliferate.rs"]
mod proliferate;
pub(super) use crate::game::types::venture::projection as venture;

#[cfg(test)]
#[path = "projection_scope_tests.rs"]
mod scope_tests;

/// Public opaque cards, emblems and tokens have graph identities without a
/// definition-bearing card row. Issue them before projection pruning.
#[cold]
#[inline(never)]
pub(in crate::game) fn unlisted_public_zone_handles(
    engine: &MagicEngine,
    projection: &mut ViewerProjection,
    viewer: PlayerId,
) -> Vec<u64> {
    let mut handles = Vec::new();
    for (_, region) in engine.rules_query().active_game().regions.iter() {
        if region.visibility != VisibilityPolicy::Public
            || matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Stack)
        {
            continue;
        }
        for object in &region.loose_objects {
            let Some(state) = engine.rules_query().object(*object) else {
                continue;
            };
            if matches!(
                state.representation,
                crate::state::Representation::Emblem { .. }
            ) || state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
                && engine.recipient_definition(viewer, *object).is_none()
                // A token outside the battlefield stays until state-based
                // actions are checked (rule 704.5d). No card row names it.
                || state.representation.card_like().is_some()
                    && engine.card_definition(*object).is_none()
            {
                handles.push(projection.handle(*object));
            }
        }
    }
    handles
}

impl MagicEngine {
    /// Derives the current characteristics of a live object.
    ///
    /// # Errors
    ///
    /// Returns a typed characteristic error for an unknown object or an
    /// unsupported or inconsistent representation.
    pub fn current_characteristics(
        &self,
        object: ObjectId,
    ) -> Result<CurrentCharacteristics, CharacteristicError> {
        self.rules_query().current_characteristics(object)
    }

    /// As [`Self::current_characteristics`], shared with the memo rather
    /// than copied.
    ///
    /// # Errors
    /// Returns the characteristic error of the derivation.
    pub fn current_characteristics_shared(
        &self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        self.rules_query().current_characteristics_shared(object)
    }

    #[must_use]
    pub fn project(&self, viewer: PlayerId) -> MagicView {
        let mut projection = ViewerProjection::new(viewer, 1);
        self.project_with(&mut projection)
    }

    /// Produces the view search reads, without presentation-only work.
    ///
    /// # Panics
    ///
    /// Panics when the viewer is not a player of this match.
    #[must_use]
    pub fn project_for_search(&self, viewer: PlayerId) -> MagicView {
        let mut projection = ViewerProjection::for_search_oneshot(viewer, 1);
        self.project_with(&mut projection)
    }

    /// Whether passing priority is the one thing `viewer` may do; see
    /// [`Self::priority_offers`].
    #[must_use]
    pub fn only_pass_offered(&self, viewer: PlayerId) -> bool {
        self.priority_offers(viewer) == Some(true)
    }

    /// What `viewer` may do with priority, found from the offers alone,
    /// without the rest of a view, since a search playing out a turn asks at
    /// every transition: `None` when the priority is not `viewer`'s to use
    /// (a command in flight, the game over, someone else's), `Some(true)`
    /// when passing is all, and `Some(false)` when anything else is offered.
    /// Concession is a match control, never a move, so it is not counted.
    ///
    /// # Panics
    /// Memo verification asserts that direct and projected priority offers agree.
    #[must_use]
    pub fn priority_offers(&self, viewer: PlayerId) -> Option<bool> {
        let _span = crate::state::profile::span("only_pass_offered");
        if self.in_flight.is_some()
            || self.project_terminal().is_some()
            || self
                .priority_holder()
                .is_none_or(|holder| self.authority_over(holder) != viewer)
        {
            return None;
        }
        if self.priority_mana_offer(viewer) {
            return Some(false);
        }
        if let Some(only_pass) =
            super::analysis::direct_search::try_direct_priority_only_pass(self, viewer)
        {
            if crate::state::verifying_memos() {
                let mut projection = ViewerProjection::for_search_oneshot(viewer, 1);
                let mut characteristics = self.characteristic_query();
                let reference = self
                    .project_actions(viewer, &mut projection, &mut characteristics)
                    .iter()
                    .all(|offer| {
                        matches!(
                            offer.kind,
                            super::VisibleActionKind::PassPriority
                                | super::VisibleActionKind::Concede
                        )
                    });
                assert_eq!(
                    only_pass, reference,
                    "direct priority_only_pass disagreed with project_actions"
                );
            }
            return Some(only_pass);
        }
        let mut projection = ViewerProjection::for_search_oneshot(viewer, 1);
        let mut characteristics = self.characteristic_query();
        Some(
            self.project_actions(viewer, &mut projection, &mut characteristics)
                .iter()
                .all(|offer| {
                    matches!(
                        offer.kind,
                        super::VisibleActionKind::PassPriority | super::VisibleActionKind::Concede
                    )
                }),
        )
    }

    /// A search view with no offers, for a position that will only be
    /// evaluated.
    #[must_use]
    pub fn project_for_evaluation(&self, viewer: PlayerId) -> MagicView {
        let mut projection = ViewerProjection::for_evaluation(viewer, 1);
        self.project_with(&mut projection)
    }

    /// Produces a view while retaining connection-scoped opaque handles.
    ///
    /// # Panics
    ///
    /// Panics when the projection belongs to a player outside this match.
    #[must_use]
    pub fn project_with(&self, projection: &mut ViewerProjection) -> MagicView {
        let _span = crate::state::profile::span("project_with");
        crate::state::search_profile::count("projection");
        let _verification = (self.execution_mode == crate::ExecutionMode::Checked)
            .then(crate::state::MemoVerification::enter);
        let viewer = projection.viewer();
        assert!(
            self.player(viewer).is_some(),
            "projection viewer must be a player"
        );
        {
            let _span = crate::state::profile::span("project_begin");
            if projection.tracks_epochs() {
                projection.begin_projection(self.hidden_identity_epochs());
            }
        }
        let mut characteristics = self.characteristic_query();
        // A search reading its own announcement in progress can only answer
        // its prompts: the offers of a fresh decision are not asked for.
        let announcing = projection.is_search()
            && self.in_flight.as_ref().is_some_and(|cursor| {
                cursor.meta.player == viewer
                    && matches!(
                        cursor.subject,
                        super::in_flight::InFlightSubject::Cast(_)
                            | super::in_flight::InFlightSubject::CastBack(_)
                            | super::in_flight::InFlightSubject::ActivatedAbility(_)
                    )
            });
        let offers = !announcing && projection.needs_offers();
        let mut actions = if offers {
            let _span = crate::state::profile::span("project_actions");
            self.project_actions(viewer, projection, &mut characteristics)
        } else {
            Vec::new()
        };
        if offers {
            let _span = crate::state::profile::span("project_previews");
            self.project_action_previews(viewer, projection, &mut actions);
        }
        let terminal = {
            let _span = crate::state::profile::span("project_terminal");
            self.project_terminal()
        };
        let span_rest = crate::state::profile::span("project_rest");
        // Project players, battlefield, and stack before in-flight decisions so
        // ViewerProjection issues handles in the exact canonical field order.
        let players = {
            let _span = crate::state::profile::span("project_players");
            self.project_players(viewer, projection)
        };
        let battlefield = {
            let _span = crate::state::profile::span("project_battlefield");
            self.project_battlefield(viewer, projection, &mut characteristics)
        };
        let stack = {
            let _span = crate::state::profile::span("project_stack");
            self.project_stack(viewer, projection)
        };
        let decisions = if self.in_flight.is_some() {
            self.project_in_flight_decisions(viewer, projection)
        } else {
            InFlightDecisions::default()
        };
        let view = MagicView {
            viewer,
            revision: self.state.revision,
            players,
            battlefield,
            stack,
            variable: decisions.variable,
            mode: decisions.mode,
            decision: decisions.decision,
            decision_source: decisions.decision_source,
            object_choice: decisions.object_choice,
            value_choice: decisions.value_choice,
            tap_state: decisions.tap_state,
            basic_land_type: decisions.basic_land_type,
            text_word: decisions.text_word,
            mana_ability: decisions.mana_ability,
            damage_order: decisions.damage_order,
            replacement: decisions.replacement,
            object_group: decisions.object_group,
            venture: decisions.venture,
            proliferate: decisions.proliferate,
            component: decisions.component,
            trigger_order: decisions.trigger_order,
            discard_placement: decisions.discard_placement,
            payment: decisions.payment,
            turn: self.project_turn(),
            priority: self.project_priority(&actions),
            zones: {
                let _span = crate::state::profile::span("project_zones");
                self.project_zones(viewer, projection)
            },
            permanent_details: if projection.is_search() {
                Vec::new()
            } else {
                let _span = crate::state::profile::span("project_permanent_details");
                self.project_permanent_details(projection, &mut characteristics)
            },
            combat: {
                let _span = crate::state::profile::span("project_combat");
                self.project_combat(projection)
            },
            // After everything else, which issued the handles it names. A
            // search reads the history from the state.
            history: if projection.is_search() {
                Vec::new()
            } else {
                self.project_history(viewer, projection)
            },
            actions,
            terminal,
            projected_event: EventSeq(self.state.next_event.0.saturating_sub(1)),
        };
        drop(span_rest);
        {
            let _span = crate::state::profile::span("project_finish");
            // The player-view graph also names opaque cards in public zones.
            // Keep those identities in the connection projection even though
            // the legacy presentation view has no VisibleCard for them.
            if projection.purpose() == ProjectionPurpose::PlayerView {
                unlisted_public_zone_handles(self, projection, viewer);
            }
            projection.finish_projection();
        }
        view
    }

    #[cold]
    #[inline(never)]
    fn project_in_flight_decisions(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> InFlightDecisions {
        InFlightDecisions {
            variable: self.project_variable(viewer),
            mode: self.project_mode(viewer),
            decision: {
                let _span = crate::state::profile::span("project_decision");
                self.project_decision(viewer, projection)
            },
            decision_source: {
                let _span = crate::state::profile::span("project_decision_source");
                self.project_decision_source(viewer, projection)
            },
            object_choice: self.project_object_choice(viewer, projection),
            value_choice: super::value_choice::project(self, viewer),
            tap_state: {
                let _span = crate::state::profile::span("project_tap_state");
                self.project_tap_state(viewer, projection)
            },
            basic_land_type: self.project_basic_land_type(viewer),
            text_word: self.project_text_word(projection),
            mana_ability: {
                let _span = crate::state::profile::span("project_mana_ability");
                self.project_mana_ability(viewer, projection)
            },
            damage_order: self.project_damage_order(viewer, projection),
            replacement: {
                let _span = crate::state::profile::span("project_replacement");
                self.project_replacement(viewer, projection)
            },
            object_group: self.project_object_group(viewer, projection),
            venture: venture::choice(self, viewer),
            proliferate: proliferate::project(self, viewer, projection),
            component: self.project_component(viewer),
            trigger_order: {
                let _span = crate::state::profile::span("project_trigger_order");
                self.project_trigger_order(viewer, projection)
            },
            discard_placement: self.project_discard_placement(viewer, projection),
            payment: {
                let _span = crate::state::profile::span("project_payment");
                self.project_payment(viewer, projection)
            },
        }
    }

    pub(in crate::game) fn hidden_identity_epochs(&self) -> BTreeMap<IdentityBoundary, u64> {
        let mut epochs = BTreeMap::new();
        let query = self.rules_query();
        let game = query.address().game;
        for (region_id, region) in query.active_game().regions.iter() {
            if region.visibility.requires_identity_epoch() {
                epochs.insert((game, region_id, None), region.identity_epoch);
            }
            for (container_id, container) in region.containers.iter() {
                if container.visibility.requires_identity_epoch() {
                    epochs.insert(
                        (game, region_id, Some(container_id)),
                        container.identity_epoch,
                    );
                }
            }
        }
        epochs
    }

    pub(in crate::game) fn project_cards(
        &self,
        viewer: PlayerId,
        objects: &[ObjectId],
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleCard> {
        objects
            .iter()
            .filter_map(|object| {
                let state = self.rules_query().object(*object)?;
                // Non-card objects can wait in a hand until state-based actions.
                if state.is_token()
                    && self
                        .rules_query()
                        .active_game()
                        .regions
                        .get(state.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Hand)
                {
                    return None;
                }
                let definition = if state.representation.card_like()?.face.face_down.is_some() {
                    self.recipient_definition(viewer, *object)?
                } else {
                    self.card_definition(*object)?
                };
                let owner = self.owner(*object)?;
                Some(VisibleCard {
                    handle: projection.handle(*object),
                    definition,
                    owner,
                    lineage: projection.lineage(*object),
                })
            })
            .collect()
    }

    pub(in crate::game) fn viewer_controls_player(
        &self,
        viewer: PlayerId,
        player: PlayerId,
    ) -> bool {
        let query = self.rules_query();
        query.player(viewer).is_some()
            && query.player(player).is_some()
            && (viewer == player
                || self.decision_authority(player) == Some(viewer)
                || query.has_controlled_player_knowledge(viewer, player))
    }

    pub(in crate::game) fn object_knowledge(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> crate::state::KnowledgeMask {
        self.recipient_object_knowledge(viewer, object)
    }

    fn project_battlefield(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        query: &mut ScopedCharacteristicQuery<'_>,
    ) -> Vec<VisiblePermanent> {
        let battlefield = self.objects_in(self.location(ZoneKind::Battlefield, None));
        let mut out = Vec::with_capacity(battlefield.len());
        for &object in battlefield {
            if let Some(card) = self.project_permanent(viewer, object, projection, query) {
                out.push(card);
            }
        }
        out
    }

    fn project_permanent(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        projection: &mut ViewerProjection,
        query: &mut ScopedCharacteristicQuery<'_>,
    ) -> Option<VisiblePermanent> {
        let state = self.rules_query().object(object)?;
        let ObjectRole::Permanent(permanent) = &state.role else {
            return None;
        };
        let characteristics = query.derive_shared(object).ok()?;
        Some(VisiblePermanent {
            handle: projection.handle(object),
            lineage: projection.lineage(object),
            // A token entered with its definition in the sight of each player,
            // so turning it face down hides no identity. An opponent has no
            // card behind it that could leave the battlefield unknown.
            definition: if state.representation.card_like()?.face.face_down.is_some()
                && !matches!(
                    state.representation.card_like()?.substrate,
                    crate::state::CardSubstrate::Token { .. }
                )
                && !self.viewer_controls_player(viewer, characteristics.controller?)
                && !self
                    .object_knowledge(viewer, object)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            {
                crate::VisiblePermanentDefinition::FaceDown
            } else {
                match &state.representation.card_like()?.substrate {
                    crate::state::CardSubstrate::Opaque { .. } => {
                        crate::VisiblePermanentDefinition::FaceDown
                    }
                    crate::state::CardSubstrate::Components { definition, .. }
                    | crate::state::CardSubstrate::Virtual { definition, .. } => {
                        crate::VisiblePermanentDefinition::Card(*definition)
                    }
                    crate::state::CardSubstrate::Token { definition, .. } => {
                        crate::VisiblePermanentDefinition::Token(*definition)
                    }
                }
            },
            owner: self.owner(object)?,
            controller: characteristics.controller?,
            // The unified view carries staged mana selections in its pending
            // continuation. They are not committed tap state, and exposing
            // them on the battlefield would also disclose an opponent's
            // private payment choices. Keep the legacy preview unchanged.
            tapped: permanent.tapped
                || (projection.purpose() != ProjectionPurpose::PlayerView
                    && self.in_flight.as_ref().is_some_and(|value| {
                        self.viewer_controls_player(viewer, value.decision_player)
                            && value
                                .activated_mana_abilities
                                .iter()
                                .any(|activation| activation.source == object)
                    })),
            damage: permanent.damage.marked.get(),
            power: characteristics.power.map(vizier_core::CheckedI64::get),
            toughness: characteristics.toughness.map(vizier_core::CheckedI64::get),
            face_down: state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some()),
            colors: colors(characteristics.colors),
        })
    }

    fn project_stack(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleStackObject> {
        self.stack_objects()
            .iter()
            .copied()
            .filter_map(|object| self.project_stack_object(viewer, object, projection))
            .collect()
    }

    fn project_stack_object(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleStackObject> {
        let state = self.rules_query().object(object)?;
        let inherent_choices = crate::state::StackChoices::default();
        let (controller, choices, stack_ability) = match &state.role {
            ObjectRole::InherentAbility(ability) => (ability.controller, &inherent_choices, None),
            ObjectRole::Spell(spell) => (spell.controller, &spell.choices, None),
            ObjectRole::StackAbility(ability) => {
                (ability.controller, &ability.choices, Some(ability.as_ref()))
            }
            ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Emblem { .. } => {
                return None;
            }
        };
        let source = stack_ability
            .and_then(|ability| self.stack_ability_source(viewer, &ability.source, projection));
        let emblem = stack_ability
            .and_then(|ability| self.public_emblem_source(viewer, &ability.source))
            .map(|(object, definition)| (projection.handle(object), definition));
        let (rules_text, rules_text_complete) = match stack_ability {
            _ if !projection.needs_rendered_text() => (Vec::new(), false),
            _ if matches!(state.role, ObjectRole::InherentAbility(_)) => {
                let ObjectRole::InherentAbility(ability) = &state.role else {
                    unreachable!()
                };
                (super::speed::visible_text(ability.kind), true)
            }
            Some(ability) => source.as_ref().map_or((Vec::new(), false), |source| {
                self.project_characteristic_rules_text(
                    source.state,
                    &source.characteristics,
                    Some(ability.definition),
                )
            }),
            None => self.project_rules_text(object, state, None),
        };
        Some(VisibleStackObject {
            split_face_index: self.project_split_face_index(object),
            entered_at: Some(state.entered_location_at.0),
            object_kind: Some(if matches!(state.role, ObjectRole::InherentAbility(_)) {
                crate::VisibleStackObjectKind::TriggeredAbility
            } else {
                stack::object_kind(stack_ability)
            }),
            source: source
                .as_ref()
                .and_then(|source| source.handle)
                .or_else(|| emblem.map(|(handle, _)| handle)),
            source_definition: source
                .as_ref()
                .and_then(|source| source.state.representation.card_like()?.card_definition())
                .or_else(|| emblem.map(|(_, definition)| definition)),
            handle: projection.handle(object),
            lineage: projection.lineage(object),
            owner: self.owner(object)?,
            controller,
            definition: if state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
                && !self.viewer_controls_player(viewer, controller)
                && !self
                    .object_knowledge(viewer, object)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            {
                None
            } else {
                self.card_definition(object)
            },
            face_down: state
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some()),
            targets: choices
                .targets()
                .filter_map(|target| match target {
                    TargetRef::Object(object) if self.rules_query().object(*object).is_none() => {
                        None
                    }
                    TargetRef::Object(_) | TargetRef::Player(_) | TargetRef::Team(_) => {
                        Some(project_target_ref(target, projection))
                    }
                })
                .collect(),
            variables: choices
                .variables
                .iter()
                .map(|(id, value)| VisibleVariable {
                    id: *id,
                    value: *value,
                })
                .collect(),
            rules_text,
            rules_text_complete,
            colors: self
                .current_characteristics(object)
                .map(|current| colors(current.colors))
                .unwrap_or_default(),
        })
    }

    fn project_turn(&self) -> VisibleTurn {
        let turn = &self.active_flow().turn;
        let (ordinal, active_player) = if super::opening_start::chooser(self).is_some() {
            (0, None)
        } else {
            (turn.ordinal, turn.player.active())
        };
        VisibleTurn {
            id: turn.turn.0,
            ordinal,
            active_player,
            phase: turn.phase,
            step: turn.step,
            step_ordinal: turn.step_ordinal,
            cleanup_iteration: turn.cleanup_iteration,
            upcoming_players: turn
                .upcoming_turns_iter()
                .map(|grant| grant.player)
                .collect(),
        }
    }

    fn project_priority(&self, actions: &[ActionOffer]) -> VisiblePriorityContext {
        let (grant_id, holder) = match self.active_flow().priority {
            PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => (0, None),
            PriorityState::Window {
                holder, revision, ..
            } => (revision.0, Some(holder)),
        };
        VisiblePriorityContext {
            grant_id,
            holder,
            cause: self.last_priority_grant_cause,
            stack_size: checked_len(self.stack_objects().len()),
            // Match controls and mana alone do not hold priority. Mana is
            // only worth producing to pay for something, and anything payable
            // would appear here as its own cast or activation offer.
            has_useful_actions: contains_useful_action(actions),
        }
    }

    #[inline(never)]
    fn project_decision(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleTargetDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let player_candidates = match &in_flight.stage {
            super::in_flight::InFlightStage::PlayerChoice { candidates, .. } => {
                Some(candidates.clone())
            }
            super::in_flight::InFlightStage::EntryValues(_)
                if matches!(
                    super::entry_values::current_kind(self, in_flight),
                    Some(
                        vizier_content_magic::EntryValueKind::Opponent
                            | vizier_content_magic::EntryValueKind::ControllingOpponent
                            | vizier_content_magic::EntryValueKind::LookedAtOpponent
                    )
                ) =>
            {
                Some(super::entry_values::opponents(
                    self,
                    in_flight.decision_player,
                ))
            }
            super::in_flight::InFlightStage::EntryValues(_)
                if super::entry_values::current_kind(self, in_flight)
                    == Some(vizier_content_magic::EntryValueKind::Player) =>
            {
                Some(self.participating_players())
            }
            InFlightStage::EntryValues(_)
            | InFlightStage::ValueChoice { .. }
            | InFlightStage::CoinFlipDecision { .. }
            | InFlightStage::TriggerOrder { .. }
            | InFlightStage::Modes { .. }
            | InFlightStage::Variables { .. }
            | InFlightStage::Targets { .. }
            | InFlightStage::ObjectChoice { .. }
            | InFlightStage::TapStateChoice { .. }
            | InFlightStage::TextWordChoice { .. }
            | InFlightStage::ManaAbilityChoice { .. }
            | InFlightStage::DamageOrder { .. }
            | InFlightStage::ReplacementChoice { .. }
            | InFlightStage::ObjectGroupChoice { .. }
            | InFlightStage::VentureChoice { .. }
            | InFlightStage::ProliferateChoice { .. }
            | InFlightStage::ComponentChoice { .. }
            | InFlightStage::DiscardPlacementChoice { .. }
            | InFlightStage::Payment(_) => None,
        };
        if let Some(candidates) = player_candidates {
            let authority = self.decision_authority(in_flight.decision_player)?;
            if authority != viewer {
                return None;
            }
            let candidates = candidates
                .iter()
                .copied()
                .map(VisibleTarget::Player)
                .collect::<Vec<_>>();
            return Some(VisibleTargetDecision {
                id: in_flight.decision,
                options: candidates.clone(),
                revision: in_flight.decision_revision,
                subject: in_flight.decision_player,
                authority,
                cancelable: super::gift::can_cancel(self, in_flight),
                prompt: "Choose an opponent".to_owned(),
                groups: vec![TargetGroupRequest {
                    id: 0,
                    occurrence_id: in_flight
                        .decision
                        .0
                        .checked_mul(1_000)
                        .expect("player-choice occurrence identity"),
                    minimum: u32::from(!super::gift::pending(in_flight)),
                    maximum: 1,
                    ordered: false,
                    allow_repeated: false,
                    candidates,
                    candidate_partitions: Vec::new(),
                    relations: Vec::new(),
                    prompt: "Choose an opponent".to_owned(),
                    division_total: None,
                    division_at_most: false,
                }],
            });
        }
        let copy_group;
        let (target_groups, choices) = if let super::in_flight::InFlightStage::Targets {
            groups,
            choices,
        } = &in_flight.stage
        {
            (groups.as_slice(), Some(choices))
        } else {
            // A land play asks what the land copies as it enters.
            copy_group = [super::entry_values::copy_source_group(self, in_flight)?];
            (copy_group.as_slice(), None)
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        if authority != viewer {
            return None;
        }
        let attachment =
            super::resolution_evaluation::region_card_move::selected_aura(in_flight).is_some();
        let attachment_prompt = "Choose what the Aura enchants";
        let distribution = super::resolution_evaluation::counter_distribution::total(in_flight);
        let allocating = super::resolution_evaluation::counter_distribution::pending(in_flight);
        let distribution_prompt = "Distribute counters";
        let division = distribution.or_else(|| {
            choices
                .filter(|_| !attachment)
                .and_then(|choices| self.target_division_total(in_flight.subject, choices))
        });
        let groups = target_groups
            .iter()
            .map(|group| TargetGroupRequest {
                id: group.id,
                occurrence_id: in_flight
                    .decision
                    .0
                    .checked_mul(1_000)
                    .and_then(|value| value.checked_add(u64::from(group.id)))
                    .expect("target occurrence identity"),
                minimum: group.minimum,
                maximum: if group.allow_repeated {
                    group.maximum
                } else {
                    group.maximum.min(checked_len(group.legal_targets.len()))
                },
                ordered: group.ordered,
                allow_repeated: group.allow_repeated,
                candidates: group
                    .legal_targets
                    .iter()
                    .copied()
                    .map(|target| project_domain_target(target, projection))
                    .collect(),
                candidate_partitions: group
                    .candidate_partitions
                    .iter()
                    .map(|partition| {
                        partition
                            .iter()
                            .copied()
                            .map(|target| project_domain_target(target, projection))
                            .collect()
                    })
                    .collect(),
                relations: group
                    .relations
                    .iter()
                    .map(|relation| project_relation(relation, projection))
                    .collect(),
                prompt: if attachment {
                    attachment_prompt.to_owned()
                } else if let Some(kind) =
                    super::resolution_evaluation::counter_distribution::kind(in_flight, group.id)
                {
                    format!(
                        "Choose a token for one {} counter",
                        super::value_choice::counter_name(kind)
                    )
                } else if allocating {
                    distribution_prompt.to_owned()
                } else {
                    format!("Target {}", group.id)
                },
                division_total: division
                    .filter(|(id, _)| *id == group.id)
                    .map(|(_, total)| total),
                division_at_most: distribution.is_none()
                    && division.is_some_and(|(id, _)| id == group.id)
                    && self.divides_at_most(in_flight.subject),
            })
            .collect::<Vec<_>>();
        let options: Vec<VisibleTarget> = groups
            .iter()
            .flat_map(|group| group.candidates.iter().copied())
            .collect();
        Some(VisibleTargetDecision {
            id: in_flight.decision,
            options: options.clone(),
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: !attachment
                && !allocating
                && in_flight.decision_player == in_flight.meta.player
                && !super::controlled_play::is_instructed_cast(self, in_flight.subject),
            prompt: if attachment {
                attachment_prompt.to_owned()
            } else if allocating {
                distribution_prompt.to_owned()
            } else if choices.is_none() {
                "Choose what to copy".to_owned()
            } else {
                "Choose targets".to_owned()
            },
            groups,
        })
    }

    #[cold]
    #[inline(never)]
    fn project_variable(&self, viewer: PlayerId) -> Option<VisibleVariableDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::Variables { variables, .. } = &in_flight.stage else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        if authority != viewer {
            return None;
        }
        let prompt = match in_flight.subject {
            InFlightSubject::ResolutionAbility(_)
                if super::resolution_evaluation::bidding::request(in_flight).is_some() =>
            {
                if self.variable_choice_can_cancel(in_flight.subject) {
                    let high = variables[0].minimum.get() - 1;
                    format!("High bid: {high}. Bid more life or decline to pass.")
                } else {
                    "Choose an opening life bid, including zero.".to_owned()
                }
            }
            InFlightSubject::ResolutionAbility(object) => {
                if self
                    .resolution_effect_variable(object)
                    .is_ok_and(|variable| variable.is_some())
                {
                    "Choose amount"
                } else {
                    "Choose amount to pay"
                }
                .to_owned()
            }
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_) => {
                super::additional_cost::counted::evidence_reduction(self, in_flight.subject)
                    .map_or_else(
                        || "Choose X".to_owned(),
                        |(threshold, reduces)| {
                            format!(
                                "Collect evidence {threshold}? Choose 0 to decline or 1 to pay {{{reduces}}} less."
                            )
                        },
                    )
            }
            InFlightSubject::PlayLand(_)
            | InFlightSubject::ActivatedAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => "Choose X".to_owned(),
        };
        Some(VisibleVariableDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: self.variable_choice_can_cancel(in_flight.subject),
            prompt,
            variables: variables.clone(),
        })
    }

    #[cold]
    #[inline(never)]
    fn project_object_choice(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleObjectChoiceDecision> {
        if let Some(choice) = restriction_ignore::object_choice(self, viewer, projection) {
            return Some(choice);
        }
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::ObjectChoice { candidates, chosen } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        let object = in_flight.subject.object_opt();
        let special_effect = subject::special_action(in_flight.subject);
        let optional_resolution = object.is_some_and(|object| {
            super::optional_resolution::current_candidates(self, object).is_some()
        });
        let resolution_resource_payment = object.is_some_and(|object| {
            super::resolution_resource_payment::current_candidates(self, object).is_some()
        });
        let resolution_ante_payment = object.is_some_and(|object| {
            super::resolution_ante_payment::current_candidates(self, object).is_some()
        });
        let destruction_choice =
            object.and_then(|object| super::optional_destruction::current_optional(self, object));
        let resolution_permanent_selection = object.is_some_and(|object| {
            super::resolution_permanent_selection::current_candidates(self, object, chosen)
                .is_some()
        });
        let resolution_discard = object.is_some_and(|object| {
            super::resolution_discard::current_candidates(self, object, chosen).is_some()
        });
        let random_hand_life_payment = object.is_some_and(|object| {
            super::resolution_evaluation::random_hand_life_candidates(self, object).is_some()
        });
        let attachment_reassignment = object.is_some_and(|object| {
            super::optional_attachment::current_candidates(self, object).is_some()
        });
        let library_top_prompt = object
            .and_then(|object| super::library_top_reorder::choice_prompt(self, object, chosen));
        let library_top_exile = object
            .is_some_and(|object| super::library_top_exile::handles_object_choice(self, object));
        let repeated_graveyard_choice = object.is_some_and(|object| {
            super::repeated_graveyard_choice::current_candidates(self, object, chosen).is_some()
        });
        let ordered_zone_move = object.is_some_and(|object| {
            super::ordered_zone_move::current_candidates(self, object, chosen).is_some()
        });
        let defender_partition = object.is_some_and(|object| {
            super::combat_partition::current_candidates(self, object, chosen).is_some()
        });
        let attacker_payment_order = object
            .is_some_and(|object| super::combat_target_payment::order::pending_order(self, object));
        let first_willing_choice =
            object.and_then(|object| super::destruction_life_payment::choice::prompt(self, object));
        let controlled_play = object.is_some_and(|object| {
            super::controlled_play::current_candidates(self, object).is_some()
        });
        let evaluated_copy = object.is_some_and(|object| {
            super::resolution_evaluation::entry_copy::current(self, object).is_some()
        });
        let copy_entry = evaluated_copy
            || object.is_some_and(|object| {
                super::copy_entry::current_candidates(self, object, chosen).is_some()
            });
        let random_block_assignment = special_effect.is_some_and(|effect| {
            super::random_block_assignment::current_candidates(self, effect, chosen).is_some()
        });
        let plot_library = object
            .is_some_and(|object| super::plot_library::current_candidates(self, object).is_some());
        let optional = self.object_choice_can_cancel();
        let marked_land = object.is_some_and(|object| {
            super::marked_land::current_cleanup_candidates(self, object).is_some()
        });
        let chosen_discard = object.is_some_and(|object| {
            super::resolution_evaluation::discard_candidates(self, object, chosen).is_some()
        });
        let chosen_source_prevention = object.is_some_and(|object| {
            super::resolution_evaluation::source_candidates(self, object).is_some()
        });
        let blight = object.is_some_and(|object| {
            super::resolution_evaluation::blight_candidates(self, object).is_some()
        });
        let cloak_subset = super::resolution_evaluation::cloak_subset::pending(self);
        let populate = object.is_some_and(|object| {
            super::resolution_evaluation::populate_candidates(self, object).is_some()
        });
        let library_search = object.is_some_and(|object| {
            super::library_search::current_candidates(self, object).is_some()
        });
        let target_hand_search = object.is_some_and(|object| {
            super::target_hand_search::current_candidates(self, object, chosen).is_some()
        });
        let offers_a_set =
            object.is_some_and(|object| super::object_choice::offers_a_set(self, object, chosen));
        let untap_choice = object.and_then(|object| self.current_untap_choice_type(object, chosen));
        if authority != viewer {
            return None;
        }
        let presented = object_choice_progress::candidates(
            projection,
            candidates,
            chosen_source_prevention
                || chosen_discard
                || populate
                || blight
                || cloak_subset
                || attacker_payment_order
                || first_willing_choice.is_some()
                || offers_a_set
                || evaluated_copy,
        );
        Some(VisibleObjectChoiceDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: optional,
            prompt: if in_flight.subject == super::in_flight::InFlightSubject::TurnBoundary {
                "Choose a legendary permanent to keep for one of these names".to_owned()
            } else if attacker_payment_order {
                "Choose the next attacker for a payment offer".to_owned()
            } else if let Some(prompt) = first_willing_choice {
                prompt.to_owned()
            } else if blight {
                "Choose a creature you control to blight".to_owned()
            } else if cloak_subset {
                "Choose a face-up creature with disguise to cloak, or finish choosing".to_owned()
            } else if populate {
                "Choose a creature token you control to copy".to_owned()
            } else if plot_library {
                "Choose a nonland card to plot, or decline".to_owned()
            } else if optional_resolution {
                super::optional_resolution::prompt(self, object.expect("optional source"))
                    .unwrap_or("Make the optional choice?")
                    .to_owned()
            } else if resolution_resource_payment {
                super::resolution_resource_payment::prompt(
                    self,
                    object.expect("life-payment source"),
                )
                .unwrap_or_else(|| "Pay life?".to_owned())
            } else if resolution_ante_payment {
                super::resolution_ante_payment::prompt(self, object.expect("ante-payment source"))
                    .unwrap_or("Ante the top card of your library?")
                    .to_owned()
            } else if random_hand_life_payment {
                "Pay life to keep the revealed card?".to_owned()
            } else if destruction_choice.is_some() {
                if destruction_choice == Some(true) {
                    "Choose up to one object to destroy"
                } else {
                    "Choose one object to destroy"
                }
                .to_owned()
            } else if resolution_permanent_selection {
                "Choose permanents, then cancel to finish".to_owned()
            } else if resolution_discard {
                "Choose cards to discard, or cancel to decline".to_owned()
            } else if attachment_reassignment {
                super::optional_attachment::prompt(self, object).to_owned()
            } else if let Some(prompt) = library_top_prompt {
                prompt.to_owned()
            } else if repeated_graveyard_choice {
                "Choose a card from that graveyard".to_owned()
            } else if library_top_exile || ordered_zone_move {
                "Choose the next card to put on top".to_owned()
            } else if defender_partition {
                if super::combat_partition::choosing_attackers(
                    self,
                    object.expect("defender-partition source"),
                    chosen,
                ) {
                    "Choose attackers for the left pile"
                } else {
                    "Choose creatures for the left pile"
                }
                .to_owned()
            } else if random_block_assignment {
                "Choose creatures for this blocking pile".to_owned()
            } else if controlled_play {
                "Choose a card from that player's hand".to_owned()
            } else if super::resolution_evaluation::draw_cast::instruction(self)
                .is_some_and(|request| request.exile_play.is_some())
                && object == self.active_flow().stack.live_resolving()
            {
                "Choose an exiled card to play".to_owned()
            } else if let Some(offer) = super::resolution_evaluation::draw_cast::instruction(self)
                .and_then(|request| request.offer.as_ref())
            {
                if offer.terms.lands {
                    "Choose a card to play, or cancel to decline"
                } else {
                    "Choose a card to cast, or cancel to decline"
                }
                .to_owned()
            } else if copy_entry {
                "Choose up to one permanent to copy".to_owned()
            } else if marked_land {
                "Choose a marked land".to_owned()
            } else if chosen_discard {
                "Choose a card to discard".to_owned()
            } else if chosen_source_prevention {
                super::resolution_evaluation::source_choice_prompt(self)
            } else if library_search {
                "Choose a card from your library".to_owned()
            } else if target_hand_search {
                "Choose the next card to put on top".to_owned()
            } else if let Some(permanents) = untap_choice {
                Self::untap_choice_prompt(permanents).to_owned()
            } else if optional {
                "Choose an attacking creature for the blocker".to_owned()
            } else {
                "Choose a creature to sacrifice".to_owned()
            },
            candidates: presented,
            chosen: if in_flight.subject == super::in_flight::InFlightSubject::TurnBoundary {
                chosen
                    .iter()
                    .map(|object| projection.handle(*object))
                    .collect()
            } else {
                Vec::new()
            },
        })
    }

    fn untap_choice_prompt(permanents: vizier_content_magic::UntapLimited) -> &'static str {
        match (permanents.permanent_type, permanents.nonbasic) {
            (Some(PermanentType::Creature), false) => "Choose a creature to untap",
            (Some(PermanentType::Land), false) => "Choose a land to untap",
            (Some(PermanentType::Land), true) => "Choose a nonbasic land to untap",
            (
                Some(
                    PermanentType::Creature
                    | PermanentType::Artifact
                    | PermanentType::Enchantment
                    | PermanentType::Planeswalker,
                )
                | None,
                _,
            ) => "Choose a permanent to untap",
        }
    }

    #[cold]
    #[inline(never)]
    fn project_replacement(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleReplacementDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::ReplacementChoice { options, .. } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == viewer).then(|| VisibleReplacementDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: false,
            prompt: if options
                .iter()
                .all(|option| option.kind == super::ReplacementChoiceKind::TokenCopyCreature)
            {
                "Choose a creature to copy"
            } else if options
                .iter()
                .all(|option| option.kind.optional_token_copy())
                && options.iter().any(|option| {
                    option.kind == super::ReplacementChoiceKind::MayCopyCreatureTokens
                })
            {
                "Choose a token copy replacement or decline"
            } else if options
                .iter()
                .all(|option| option.kind == super::ReplacementChoiceKind::CopyAttachedTokens)
            {
                "Create copies of an attached permanent instead, or decline"
            } else if super::life_replacement::pending(self).is_some()
                || options
                    .iter()
                    .all(|option| option.kind.is_death_zone_move())
                || super::skip_replacement::draw_replacement_order_required(self)
                || options
                    .iter()
                    .all(|option| option.kind.is_destruction_protection())
            {
                "Choose a replacement effect"
            } else {
                "Choose a replacement effect or decline"
            }
            .to_owned(),
            options: options
                .iter()
                .map(|option| VisibleReplacementOption {
                    id: option.id,
                    kind: option.kind,
                    source: option.source.map(|source| projection.handle(source)),
                    source_definition: option
                        .effect
                        .and_then(|effect| self.rules_query().effect(effect))
                        .and_then(|effect| {
                            let crate::state::RulesSource::Object(reference) = &effect.source
                            else {
                                return None;
                            };
                            let query = self.rules_query();
                            let origin = match reference {
                                crate::state::ObjectReference::Live(object) => {
                                    query.object(*object)?
                                }
                                crate::state::ObjectReference::LastKnown(id) => {
                                    &self.recipient_retained_state(viewer, *id)?.object
                                }
                            };
                            let card_reference =
                                if let ObjectRole::StackAbility(ability) = &origin.role {
                                    &ability.source
                                } else {
                                    reference
                                };
                            self.stack_ability_source(viewer, card_reference, projection)?
                                .state
                                .representation
                                .card_like()?
                                .card_definition()
                        }),
                })
                .collect(),
        })
    }

    #[cold]
    #[inline(never)]
    pub(in crate::game) fn project_component(
        &self,
        viewer: PlayerId,
    ) -> Option<VisibleComponentDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::ComponentChoice { candidates, .. } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == viewer).then(|| VisibleComponentDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: false,
            prompt: "Choose a card from outside the game".to_owned(),
            candidates: candidates
                .iter()
                .filter_map(|component| {
                    self.component_definition(*component).map(|definition| {
                        VisibleComponentCandidate {
                            component: super::VisibleComponentId::Host(*component),
                            definition,
                        }
                    })
                })
                .collect(),
        })
    }

    #[cold]
    #[inline(never)]
    fn project_discard_placement(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleDiscardPlacementDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::DiscardPlacementChoice { cards, .. } =
            &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == viewer).then(|| VisibleDiscardPlacementDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: false,
            prompt: "Choose and order cards to put on top of their libraries".to_owned(),
            cards: cards
                .iter()
                .map(|object| projection.handle(*object))
                .collect(),
        })
    }

    #[cold]
    #[inline(never)]
    fn project_tap_state(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleTapStateDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::TapStateChoice {
            target,
            optional_untap,
        } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == viewer).then(|| VisibleTapStateDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: optional_untap.is_none(),
            prompt: if optional_untap.is_some() {
                "Untap this permanent?".to_owned()
            } else {
                "Tap, untap, or decline".to_owned()
            },
            target: projection.handle(*target),
        })
    }

    #[cold]
    #[inline(never)]
    fn project_basic_land_type(&self, viewer: PlayerId) -> Option<VisibleBasicLandTypeDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let pending = super::entry_values::basic_land_type_decision(self, in_flight)?;
        (pending.authority == viewer).then(|| VisibleBasicLandTypeDecision {
            id: pending.id,
            revision: pending.expected_revision,
            subject: pending.player,
            authority: pending.authority,
            cancelable: false,
            prompt: "Choose a basic land type".to_owned(),
            options: pending.options().collect(),
        })
    }

    #[cold]
    #[inline(never)]
    fn project_text_word(
        &self,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleTextWordDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::TextWordChoice { target, domain } = in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == projection.viewer()).then(|| VisibleTextWordDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: false,
            prompt: "Choose two different words".to_owned(),
            target: projection.handle(target),
            domain,
        })
    }

    #[cold]
    #[inline(never)]
    fn project_damage_order(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleDamageOrderDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let super::in_flight::InFlightStage::DamageOrder {
            options, choices, ..
        } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        (authority == viewer).then(|| VisibleDamageOrderDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: false,
            prompt: "Choose which damage effect applies next".to_owned(),
            given: choices
                .iter()
                .filter_map(|choice| super::damage_order_share(*choice))
                .map(|share| project_share(share, projection))
                .collect(),
            options: options
                .iter()
                .map(|option| {
                    use crate::state::{DamageInterception, EffectKind, RulesSource};
                    let effect = match option.interception {
                        DamageInterception::Effect(effect)
                        | DamageInterception::EffectForObject { effect, .. }
                        | DamageInterception::EffectPart { effect, .. } => {
                            self.rules_query().effect(effect)
                        }
                        DamageInterception::DeclineForObject { .. }
                        | DamageInterception::StaticAbility { .. }
                        | DamageInterception::StaticAbilityForOccurrence { .. }
                        | DamageInterception::StaticAbilityForAffected { .. }
                        | DamageInterception::CounterBacked { .. }
                        | DamageInterception::ShieldCounter { .. } => None,
                    };
                    let source_definition = effect.and_then(|effect| {
                        let RulesSource::Object(reference) = &effect.source else {
                            return None;
                        };
                        self.stack_ability_source(viewer, reference, projection)?
                            .state
                            .representation
                            .card_like()?
                            .card_definition()
                    });
                    let prevents = option.kind == super::DamageInterceptionKind::Prevention;
                    let prevention_capacity = effect.and_then(|effect| {
                        let EffectKind::Prevention(shield) = &effect.kind else {
                            return None;
                        };
                        // A shield already applied within this damage proposal is
                        // consumed for this proposal and is absent from the offer.
                        let capacity = shield.shield.get();
                        (prevents && 0 < capacity && capacity < i64::MAX).then_some(capacity)
                    });
                    VisibleDamageInterceptionOption {
                        id: option.id,
                        kind: option.kind,
                        source: option.source.map(|source| projection.handle(source)),
                        basis: Some(option.basis()),
                        source_definition,
                        prevention_capacity,
                        share: option.share().map(|share| project_share(share, projection)),
                    }
                })
                .collect(),
        })
    }
}

fn project_share(
    share: super::DamageOrderShare,
    projection: &mut ViewerProjection,
) -> VisibleDamageShare {
    VisibleDamageShare {
        dealer: share.dealer.map(|dealer| projection.handle(dealer)),
        recipient: match share.recipient {
            DamageAffected::Player(player) => VisibleTarget::Player(player),
            DamageAffected::Object(object) => VisibleTarget::Handle(projection.handle(object)),
        },
        amount: share.amount,
    }
}

#[derive(Default)]
struct InFlightDecisions {
    variable: Option<VisibleVariableDecision>,
    mode: Option<VisibleModeDecision>,
    decision: Option<VisibleTargetDecision>,
    decision_source: Option<super::VisibleDecisionSource>,
    object_choice: Option<VisibleObjectChoiceDecision>,
    value_choice: Option<super::VisibleValueDecision>,
    tap_state: Option<VisibleTapStateDecision>,
    basic_land_type: Option<VisibleBasicLandTypeDecision>,
    text_word: Option<VisibleTextWordDecision>,
    mana_ability: Option<VisibleManaAbilityDecision>,
    damage_order: Option<VisibleDamageOrderDecision>,
    replacement: Option<VisibleReplacementDecision>,
    object_group: Option<super::VisibleObjectGroupDecision>,
    venture: Option<super::VisibleVentureDecision>,
    proliferate: Option<super::VisibleProliferateDecision>,
    component: Option<VisibleComponentDecision>,
    trigger_order: Option<super::VisibleTriggerOrderDecision>,
    discard_placement: Option<VisibleDiscardPlacementDecision>,
    payment: Option<VisibleManaPaymentDecision>,
}

fn contains_useful_action(actions: &[ActionOffer]) -> bool {
    actions.iter().any(|offer| {
        !matches!(
            offer.kind,
            VisibleActionKind::PassPriority
                | VisibleActionKind::ActivateManaAbility
                | VisibleActionKind::Concede
        )
    })
}

fn checked_len(value: usize) -> u32 {
    u32::try_from(value).expect("projected collection size")
}

fn project_target_ref(value: &TargetRef, projection: &mut ViewerProjection) -> VisibleTarget {
    match value {
        TargetRef::Player(player) => VisibleTarget::Player(*player),
        TargetRef::Object(object) => VisibleTarget::Handle(projection.handle(*object)),
        TargetRef::Team(team) => VisibleTarget::Team(team.0),
    }
}

fn project_relation(
    relation: &super::TargetGroupRelation<super::Target>,
    projection: &mut ViewerProjection,
) -> super::TargetGroupRelation<VisibleTarget> {
    super::TargetGroupRelation {
        rule: relation.rule,
        members: relation
            .members
            .iter()
            .map(|(target, values)| (project_domain_target(*target, projection), values.clone()))
            .collect(),
    }
}

fn project_domain_target(value: super::Target, projection: &mut ViewerProjection) -> VisibleTarget {
    match value {
        super::Target::Player(player) => VisibleTarget::Player(player),
        super::Target::Object(object) => VisibleTarget::Handle(projection.handle(object)),
    }
}

include!("projection_colors.rs");

#[cfg(test)]
mod useful_action_tests {
    use super::*;
    use vizier_core::StateRevision;

    #[test]
    fn mana_abilities_alone_do_not_make_a_priority_window_useful() {
        let mut offers = OfferBuilder::new(StateRevision(1), 1);
        offers.push(VisibleActionKind::PassPriority, None, "Pass priority");
        offers.push(VisibleActionKind::ActivateManaAbility, Some(1), "Add mana");
        offers.push(VisibleActionKind::Concede, None, "Concede");
        let mut offers = offers.finish();
        assert!(!contains_useful_action(&offers));

        offers.push(ActionOffer {
            id: 3,
            kind: VisibleActionKind::CastSpell,
            source: Some(2),
            ability_ordinal: None,
            ability_definition: None,
            mana_kind: None,
            triggered_mana_options: Vec::new(),
            effect: None,
            effect_handle: None,
            label: "Cast spell".to_owned(),
            object_candidates: Vec::new(),
            player_candidates: Vec::new(),
            banding_candidates: Vec::new(),
            auto_payment_sources: Vec::new(),
            damage_defaults: Vec::new(),
            preview: None,
            priority_grant_id: 1,
            expiry_revision: StateRevision(1),
        });
        assert!(contains_useful_action(&offers));
    }
}
