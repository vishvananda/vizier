//! A priority write changes the window and advances the event cursor.
//! Use the ordinary event journal directly when neither can cause other work.
use super::super::{MAXIMUM_EVENT_TRANSACTION_ENTRIES, boundary_event, faulted};
use super::{event_apply, has_pending_return, transaction};
use crate::CardPack;
use crate::game::{
    ExecutionMode, MagicCommandMeta, MagicEngine, MagicOutcome, search_history, trigger_placement,
};
use crate::state::{CauseRef, MagicEventKind, MagicState, RuleTag, RulesSource};

/// A cursor can expire a rules input even on an empty stack. Retained
/// effects can also cause disclosure, and these keywords have observers
/// that run at every event. Preserve the full path in all those cases.
pub(super) fn isolated(
    state: &MagicState,
    pack: &CardPack,
    rules: &crate::state::CharacteristicRules,
    kind: &MagicEventKind,
) -> bool {
    matches!(kind, MagicEventKind::PriorityChanged { .. })
        && (state.effects().is_empty()
            || (!state.expires_rules_input()
                && crate::state::summarize_pure_layer7_pt_effects(
                    state,
                    state.active_game_id(),
                    rules,
                )
                .is_some()))
        && ((pack.bound_keywords == [None; 2]
            && pack.ascend_keyword.is_none()
            && pack.storied_keyword.is_none())
            || state.has_static_free_battlefield(state.active_game_id(), pack.catalog(), rules))
        && !state.control_dependent_boundary(kind)
}

impl MagicEngine {
    /// The pass procedure has already validated the window and selected
    /// the next participant. A settled handoff has one event, no state-based
    /// inputs to recheck and no waiting work to place before priority.
    pub(in crate::game) fn commit_priority_handoff(
        &mut self,
        meta: MagicCommandMeta,
        kind: MagicEventKind,
    ) -> MagicOutcome {
        let source = RulesSource::Rule(RuleTag(2));
        if self.execution_mode == ExecutionMode::Checked
            || self.work_budget == 0
            || (self.pack.has_state_triggers()
                && !self
                    .rules_query()
                    .battlefield_trigger_mask()
                    .is_some_and(|mask| {
                        mask & (crate::state::battlefield_trigger_bits::STATE_TRIGGER
                            | crate::state::battlefield_trigger_bits::OTHER)
                            == 0
                    }))
            || !isolated(&self.state, &self.pack, &self.characteristic_rules, &kind)
            || trigger_placement::has_pending(&self.state, &self.pack)
            || has_pending_return(&self.state, &self.pack)
        {
            return self.commit(meta, source, vec![kind]);
        }
        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let event = boundary_event(
            &self.state,
            source,
            CauseRef::Command(meta.command_id),
            None,
            kind,
        );
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        if let Err(error) = journal.stage_settled(&event, &mut combined_change) {
            return faulted(event_apply(error));
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return faulted(event_apply(error));
        }
        let mut events = search_history::take_event_buffer(self.execution_mode);
        events.push(event);
        self.accept_events(meta, revision, events)
    }

    /// Direct fast path for tapping a plain, untapped land on a settled
    /// single-game battlefield to activate an unconditional tap mana ability
    /// with no mana cost, life cost, counter cost, triggers, or restrictions.
    /// `ExecutionMode::Checked` always takes the full path to verify parity.
    pub(in crate::game) fn try_commit_settled_mana_tap(
        &mut self,
        meta: MagicCommandMeta,
        selected: crate::game::ManaAbilityActivation,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, ObjectReference, ObjectRole, ZoneKind,
        };
        use vizier_content_magic::{
            ActivationAuthority, ActivationSourceDisposition, ActivationTiming, ActivationTracking,
        };

        if self.execution_mode == ExecutionMode::Checked
            || self.work_budget == 0
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || selected.sacrifice.is_some()
            || selected.counters_removed.is_some()
            || self.priority_holder() != Some(meta.player)
            || self.state.instances.len() != 1
            || self.state.expires_rules_input()
            || !self.rules_query().has_static_free_battlefield()
            || !self
                .rules_query()
                .battlefield_trigger_mask()
                .is_some_and(|mask| {
                    mask & (crate::state::battlefield_trigger_bits::PERMANENT_TAP
                        | crate::state::battlefield_trigger_bits::SPELL_OR_ABILITY
                        | crate::state::battlefield_trigger_bits::STATE_TRIGGER
                        | crate::state::battlefield_trigger_bits::OTHER)
                        == 0
                })
            || !self.state.active_instance().players.values().all(|player| {
                player
                    .designations
                    .iter()
                    .all(|d| self.characteristic_rules.history_only(d.kind))
            })
            || trigger_placement::has_pending(&self.state, &self.pack)
            || has_pending_return(&self.state, &self.pack)
        {
            return None;
        }
        let object = selected.source;
        let object_state = self.state.active_object(object)?;
        if object_state.location != self.location(ZoneKind::Battlefield, None)
            || !object_state.counters.is_empty()
            || object_state
                .designations
                .iter()
                .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let ObjectRole::Permanent(before_perm) = &object_state.role else {
            return None;
        };
        if before_perm.phased_out
            || before_perm.tapped
            || before_perm.base_controller != meta.player
        {
            return None;
        }
        let card = object_state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        let is_creature = self.pack.is_creature(*definition);
        if !self.pack.is_land(*definition) && !is_creature {
            return None;
        }
        if is_creature
            && !self
                .rules_query()
                .continuously_controlled_since_controllers_turn(object, meta.player)
        {
            return None;
        }
        let ability = self.effective_mana_ability_definition(object, selected.ability_ordinal)?;
        if crate::game::activation::mana_ability_needs_activation(ability)
            || !ability.additional_costs.is_empty()
            || ability.programs.condition.is_some()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            || ability.activation_time_source_counter_payment().is_some()
            || crate::game::forecast::is_ability(ability)
        {
            return None;
        }
        let program_id = ability.programs.resolution?;
        let (program, _) = self.pack.verified_program(program_id)?;
        if !program.required_capabilities.iter().all(|capability| {
            matches!(
                capability,
                vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::AddResource)
            )
        }) || vizier_content_magic::chosen_color_mana_choice::decode(program).is_some()
        {
            return None;
        }
        let activation = ability.activation.as_ref()?;
        if !activation.is_mana_ability
            || activation.loyalty_cost.is_some()
            || activation.mana_cost.is_some()
            || activation.dynamic_mana_cost.is_some()
            || activation.variable_mana_cost_counter.is_some()
            || !activation.taps_source
            || activation.untaps_source
            || activation.source_disposition != ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || activation.notes_mana_kind_slot.is_some()
            || !activation.mana_spend_restrictions.is_empty()
            || !activation.conditions.is_empty()
            || activation.timing != ActivationTiming::Any
            || activation.tracking != ActivationTracking::None
            || activation.authority != ActivationAuthority::Controller
            || activation.cost_adjustment.is_some()
            || activation.mana_kind_choices.is_empty() != selected.mana_kind.is_none()
            || selected.mana_kind.is_some_and(|pick| {
                let crate::state::ManaPick::Kind(kind) = pick else {
                    return true;
                };
                !activation
                    .mana_kind_choices
                    .iter()
                    .copied()
                    .map(crate::cardpack::map_mana_kind)
                    .any(|choice| choice == kind)
            })
            || self.mana_source_life_cost(selected) != 0
        {
            return None;
        }
        let production = self.mana_production(selected).ok()?;
        let produced_mana = production.units();
        if produced_mana.is_empty() {
            return None;
        }
        let priority_kind = self.reset_priority_mutation(meta.player);
        if self.state.control_dependent_boundary(&priority_kind) {
            return None;
        }
        let before_perm = before_perm.clone();
        let mut after_perm = before_perm.clone();
        after_perm.set_tapped(true, self.state.next_timestamp);
        let before_mana = self.player(meta.player)?.mana.clone();
        let mut after_mana = before_mana.clone();
        after_mana.extend(produced_mana.iter().cloned());
        let source = RulesSource::Object(ObjectReference::Live(object));
        let game = self.state.active_game_id();
        let record_tap_happening = self.pack.watches_object_happenings()
            && self.pack.watches_tap_ordinals()
            && !crate::game::happenings::happened(self.rules_query(), object, |known| {
                known == crate::state::Happening::Tapped
            });
        let tap_history_ctx = record_tap_happening
            .then(|| (self.active_flow_id(), self.active_flow().turn.turn));

        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let tap_event = boundary_event(
            journal.state(),
            source.clone(),
            CauseRef::Command(meta.command_id),
            None,
            MagicEventKind::PermanentChanged {
                object,
                before: before_perm,
                after: after_perm,
                tapped_by: Some(meta.player),
            },
        );
        if let Err(error) = journal.stage_settled(&tap_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let mut cause = CauseRef::Event(tap_event.sequence);
        let mut parent = Some(tap_event.sequence);
        events.push(tap_event);
        if let Some((flow, turn)) = tap_history_ctx {
            let obs = crate::state::HistoryObservation {
                flow,
                turn,
                kind: crate::state::HistoryObservationKind::Happened {
                    object: ObjectReference::Live(object),
                    happening: crate::state::Happening::Tapped,
                },
            };
            if let Some(history_kind) = plan_single_history_event(journal.state(), game, &obs) {
                let history_event = boundary_event(
                    journal.state(),
                    RulesSource::Rule(crate::game::turn_history::RULES_HISTORY),
                    cause,
                    parent,
                    history_kind,
                );
                if let Err(error) = journal.stage_settled(&history_event, &mut combined_change) {
                    return Some(faulted(event_apply(error)));
                }
                cause = CauseRef::Event(history_event.sequence);
                parent = Some(history_event.sequence);
                events.push(history_event);
            }
        }
        let mana_event = boundary_event(
            journal.state(),
            source.clone(),
            cause,
            parent,
            MagicEventKind::ManaChanged {
                game,
                player: meta.player,
                before: before_mana,
                after: after_mana,
            },
        );
        if let Err(error) = journal.stage_settled(&mana_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let priority_event = boundary_event(
            journal.state(),
            source,
            CauseRef::Event(mana_event.sequence),
            Some(mana_event.sequence),
            priority_kind,
        );
        if let Err(error) = journal.stage_settled(&priority_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        // A tap-only PermanentChanged + ManaChanged + PriorityChanged on a
        // stable battlefield with no expiring rules inputs cannot change any
        // state-based action inputs (CR 704.5).
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return Some(faulted(event_apply(error)));
        }
        events.push(mana_event);
        events.push(priority_event);
        Some(self.accept_events(meta, revision, events))
    }

    /// Whether any object in the active game holds a designation that can
    /// expire at upkeep/cleanup or affect characteristics beyond history-only
    /// permanent markers (such as cast origin or casting mana).
    pub(in crate::game) fn has_expirable_object_designations(&self) -> bool {
        if !self.state.has_objects_with_designations() {
            return false;
        }
        let game = self.state.active_game_id();
        self.state
            .objects_with_designations_in(game)
            .into_iter()
            .any(|object| {
                self.state.active_object(object).is_some_and(|state| {
                    state.designations.iter().any(|designation| {
                        designation.kind == crate::state::BLOCKED_SINCE_UPKEEP_DESIGNATION
                            || designation.duration != crate::state::Duration::Permanent
                            || !self.characteristic_rules.history_only(designation.kind)
                    })
                })
            })
    }

    /// Whether any non-battlefield zone in the active game holds an object
    /// whose card definition satisfies `pred` (or a non-card object).
    fn non_battlefield_cards_have(
        &self,
        pred: impl Fn(&CardPack, vizier_content_magic::CardDefId) -> bool,
    ) -> bool {
        use crate::state::{CardSubstrate, ComponentArrangement, ZoneKind};
        let active_game = self.active_game();
        for region in active_game.regions.values() {
            if matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Library) {
                continue;
            }
            if !region.containers.is_empty() {
                return true;
            }
            for &object in region.loose_objects.iter() {
                let Some(state) = self.state.active_object(object) else {
                    continue;
                };
                let Some(card) = state.representation.card_like() else {
                    return true;
                };
                if card.copy.is_some() || card.face.face_down.is_some() {
                    return true;
                }
                let CardSubstrate::Components {
                    definition,
                    arrangement: ComponentArrangement::Single { .. },
                    ..
                } = &card.substrate
                else {
                    return true;
                };
                if pred(&self.pack, *definition) {
                    return true;
                }
            }
        }
        false
    }

    fn has_live_non_battlefield_step_triggers(&self) -> bool {
        self.pack.has_non_battlefield_step_triggers()
            && self.non_battlefield_cards_have(CardPack::card_has_non_battlefield_step_trigger)
    }

    fn has_live_non_battlefield_etb_triggers(&self) -> bool {
        self.pack.has_non_battlefield_etb_triggers()
            && self.non_battlefield_cards_have(CardPack::card_has_non_battlefield_etb_trigger)
    }

    fn has_live_draw_card_triggers(&self) -> bool {
        self.pack.has_draw_card_triggers()
            && self.non_battlefield_cards_have(CardPack::card_has_draw_card_trigger)
    }

    #[cfg(test)]
    fn settled_single_game(&self) -> bool {
        self.settled_single_game_with_triggers(!0, false)
    }

    /// Common O(1) guard shared by settled single-game fast paths.
    /// `ExecutionMode::Checked` always returns `false` to preserve full-path verification.
    fn settled_single_game_with_triggers(
        &self,
        forbidden_triggers: u32,
        allow_same_turn_history_player_designations: bool,
    ) -> bool {
        let effects_ok = if allow_same_turn_history_player_designations {
            self.state.effects().is_empty()
                || self.state.effects().iter().all(|(_, effect)| {
                    matches!(
                        effect.duration,
                        crate::state::Duration::Permanent
                            | crate::state::Duration::UntilEndOfTurn(_)
                    )
                })
        } else {
            self.state.effects().is_empty()
        };
        self.execution_mode != ExecutionMode::Checked
            && self.work_budget != 0
            && self.in_flight.is_none()
            && self.boundary_work.is_none()
            && self.state.instances.len() == 1
            && !self.state.expires_rules_input()
            && effects_ok
            && self.rules_query().has_static_free_battlefield()
            && self
                .rules_query()
                .battlefield_trigger_mask()
                .is_some_and(|mask| mask & forbidden_triggers == 0)
            && self
                .objects_in(self.location(crate::state::ZoneKind::Command, None))
                .is_empty()
            && self.state.active_instance().designations.is_empty()
            && self.state.active_instance().players.values().all(|player| {
                let designations_ok = if allow_same_turn_history_player_designations {
                    player.designations.iter().all(|d| {
                        self.characteristic_rules.history_only(d.kind)
                            && matches!(
                                d.duration,
                                crate::state::Duration::Permanent
                                    | crate::state::Duration::UntilEndOfTurn(_)
                            )
                    })
                } else {
                    player.designations.is_empty()
                };
                designations_ok && player.counters.is_empty() && player.speed.value == 0
            })
            && !trigger_placement::has_pending(&self.state, &self.pack)
            && !has_pending_return(&self.state, &self.pack)
    }

    /// Direct fast path for playing a plain land from hand on a settled
    /// single-game battlefield.
    pub(in crate::game) fn try_commit_settled_land_play(
        &mut self,
        meta: MagicCommandMeta,
        object: vizier_core::ObjectId,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, ObjectReference, RegionPlacement, Timestamp,
            TurnUsageKind, ZoneChangeContext, ZoneChangeRequest, ZoneKind,
            battlefield_trigger_bits, propose_zone_changes,
        };

        let forbidden = battlefield_trigger_bits::ZONE_CHANGE
            | battlefield_trigger_bits::LAND_PLAYED
            | battlefield_trigger_bits::STATE_TRIGGER
            | battlefield_trigger_bits::OTHER;
        if !self.settled_single_game_with_triggers(forbidden, true)
            || self.has_live_non_battlefield_etb_triggers()
        {
            return None;
        }
        let object_state = self.state.active_object(object)?;
        if object_state.location != self.location(ZoneKind::Hand, Some(meta.player))
            || !object_state.counters.is_empty()
            || !object_state.designations.is_empty()
        {
            return None;
        }
        let card = object_state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return None;
        };
        let face_info = self.pack.face_spell_info(card.face.face)?;
        if face_info.card != *definition || !face_info.is_plain_land {
            return None;
        }
        let player_state = self.player(meta.player)?;
        if player_state.turn_usage.lands_played.get() != 0 {
            return None;
        }
        if self.original_expansion_action_allowed(*definition).ok() != Some(true) {
            return None;
        }

        let game = self.state.active_game_id();
        let timestamp = Timestamp(self.state.next_timestamp.0.saturating_add(1));
        let request = ZoneChangeRequest::move_to(
            object,
            game,
            self.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            crate::game::actions::permanent(meta.player, timestamp, false),
        )
        .with_face_down(None)
        .with_battlefield_actor(meta.player);
        let batch = propose_zone_changes(
            &self.state,
            &ZoneChangeContext {
                catalog: self.pack.catalog(),
                characteristic_rules: &self.characteristic_rules,
            },
            &[request],
        )
        .ok()?;
        let before_usage = player_state.turn_usage.clone();
        let mut after_usage = before_usage.clone();
        after_usage
            .record(TurnUsageKind::LandPlay, 1_i64.into())
            .ok()?;
        let priority_kind = self.reset_priority_mutation(meta.player);
        let source = RulesSource::Object(ObjectReference::Live(object));

        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let zone_event = boundary_event(
            journal.state(),
            source.clone(),
            CauseRef::Command(meta.command_id),
            None,
            MagicEventKind::ZoneChanged(batch),
        );
        if let Err(error) = journal.stage_settled(&zone_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let mut cause = CauseRef::Event(zone_event.sequence);
        let mut parent = Some(zone_event.sequence);
        let zone_history = match crate::game::turn_history::record(
            journal.state(),
            &self.pack,
            &self.characteristic_rules,
            (&zone_event.kind, &crate::game::turn_history::Excess::new()),
            false,
        ) {
            Ok(list) => list,
            Err(error) => return Some(faulted(error)),
        };
        events.push(zone_event);
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        for history_kind in zone_history {
            let history_event = boundary_event(
                journal.state(),
                history_source.clone(),
                cause,
                parent,
                history_kind,
            );
            if let Err(error) = journal.stage_settled(&history_event, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(history_event.sequence);
            parent = Some(history_event.sequence);
            events.push(history_event);
        }
        let usage_event = boundary_event(
            journal.state(),
            source.clone(),
            cause,
            parent,
            MagicEventKind::TurnUsageChanged {
                game,
                player: meta.player,
                before: before_usage,
                after: after_usage,
            },
        );
        if let Err(error) = journal.stage_settled(&usage_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let priority_event = boundary_event(
            journal.state(),
            source,
            CauseRef::Event(usage_event.sequence),
            Some(usage_event.sequence),
            priority_kind,
        );
        if let Err(error) = journal.stage_settled(&priority_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return Some(faulted(event_apply(error)));
        }
        events.push(usage_event);
        events.push(priority_event);
        Some(self.accept_events(meta, revision, events))
    }

    /// Whether a same-turn phase/step transition with only `TurnChanged`,
    /// `ManaChanged`, `CombatChanged`, and `PriorityChanged` events can commit
    /// directly without running state-based or trigger collection passes.
    pub(in crate::game) fn settled_isolated_phase_ready(&self) -> bool {
        use crate::state::battlefield_trigger_bits;
        let forbidden = battlefield_trigger_bits::STEP_OR_PHASE
            | battlefield_trigger_bits::STATE_TRIGGER
            | battlefield_trigger_bits::OTHER;
        self.settled_single_game_with_triggers(forbidden, true)
            && !self.has_live_non_battlefield_step_triggers()
            && !crate::game::turn::in_opening_setup(&self.state)
    }

    /// Whether a same-turn combat declaration (`DeclareAttackers` or
    /// `DeclareBlockers`) can commit directly through `EventTransaction`
    /// without running SBA or trigger scans.
    pub(in crate::game) fn settled_isolated_combat_ready(&self) -> bool {
        use crate::state::battlefield_trigger_bits;
        let forbidden = battlefield_trigger_bits::COMBAT
            | battlefield_trigger_bits::PERMANENT_TAP
            | battlefield_trigger_bits::STATE_TRIGGER
            | battlefield_trigger_bits::OTHER;
        self.settled_single_game_with_triggers(forbidden, true)
            && !self.non_battlefield_cards_have(CardPack::card_has_non_battlefield_trigger)
            && !crate::game::turn::in_opening_setup(&self.state)
    }

    /// Commits a pre-validated sequence of combat-declaration events directly
    /// through `EventTransaction`, recording `turn_history` observations for
    /// each staged event while skipping SBA and trigger collection.
    pub(in crate::game) fn commit_settled_combat_events(
        &mut self,
        meta: MagicCommandMeta,
        source: &RulesSource,
        mutations: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let mut cause = CauseRef::Command(meta.command_id);
        let mut parent = None;
        let empty_excess = crate::game::turn_history::Excess::new();
        for kind in mutations {
            let event = boundary_event(journal.state(), source.clone(), cause, parent, kind);
            if let Err(error) = journal.stage_settled(&event, &mut combined_change) {
                return faulted(event_apply(error));
            }
            cause = CauseRef::Event(event.sequence);
            parent = Some(event.sequence);
            let history = match crate::game::turn_history::record(
                journal.state(),
                &self.pack,
                &self.characteristic_rules,
                (&event.kind, &empty_excess),
                false,
            ) {
                Ok(list) => list,
                Err(error) => return faulted(error),
            };
            events.push(event);
            for history_kind in history {
                let h = boundary_event(
                    journal.state(),
                    history_source.clone(),
                    cause,
                    parent,
                    history_kind,
                );
                if let Err(error) = journal.stage_settled(&h, &mut combined_change) {
                    return faulted(event_apply(error));
                }
                cause = CauseRef::Event(h.sequence);
                parent = Some(h.sequence);
                events.push(h);
            }
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return faulted(event_apply(error));
        }
        self.accept_events(meta, revision, events)
    }

    /// Commits a pre-validated sequence of isolated phase-transition events
    /// directly through `EventTransaction`.
    pub(in crate::game) fn commit_settled_isolated_events(
        &mut self,
        meta: MagicCommandMeta,
        source: &RulesSource,
        mutations: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        let tracks_player_acts = self.pack.tracks_player_acts();
        let watches_happenings = self.pack.watches_object_happenings();
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let mut cause = CauseRef::Command(meta.command_id);
        let mut parent = None;
        for kind in mutations {
            let obs = isolated_phase_history_observation(
                journal.state(),
                &kind,
                tracks_player_acts,
                watches_happenings,
            );
            let event = boundary_event(journal.state(), source.clone(), cause, parent, kind);
            if let Err(error) = journal.stage_settled(&event, &mut combined_change) {
                return faulted(event_apply(error));
            }
            cause = CauseRef::Event(event.sequence);
            parent = Some(event.sequence);
            events.push(event);
            if let Some((game, obs)) = obs
                && let Some(history_kind) = plan_single_history_event(journal.state(), game, &obs)
            {
                let h = boundary_event(
                    journal.state(),
                    history_source.clone(),
                    cause,
                    parent,
                    history_kind,
                );
                if let Err(error) = journal.stage_settled(&h, &mut combined_change) {
                    return faulted(event_apply(error));
                }
                cause = CauseRef::Event(h.sequence);
                parent = Some(h.sequence);
                events.push(h);
            }
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return faulted(event_apply(error));
        }
        self.accept_events(meta, revision, events)
    }

    /// Direct fast path for a settled draw step (Upkeep -> Draw + 1 card drawn).
    pub(in crate::game) fn try_commit_settled_draw_step(
        &mut self,
        meta: MagicCommandMeta,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, GameInt, HistoryObservation,
            HistoryObservationKind, ObjectReference, PhaseKind, PlayerTally, PriorityState,
            StepKind, TurnUsageKind, ZoneKind, battlefield_trigger_bits,
        };
        use vizier_core::{CheckedI64, StateRevision};

        let forbidden = battlefield_trigger_bits::STEP_OR_PHASE
            | battlefield_trigger_bits::STATE_TRIGGER
            | battlefield_trigger_bits::OTHER;
        if !self.settled_single_game_with_triggers(forbidden, true)
            || self.active_flow().turn.schedule.is_some()
            || self.has_expirable_object_designations()
            || self.has_live_non_battlefield_step_triggers()
            || self.has_live_draw_card_triggers()
        {
            return None;
        }
        let active = self.active_player()?;
        let library = self.location(ZoneKind::Library, Some(active));
        let &top_card = self.objects_in(library).last()?;
        if self.pack.has_miracle() {
            let top_state = self.state.active_object(top_card)?;
            let card = top_state.representation.card_like()?;
            let CardSubstrate::Components {
                definition,
                arrangement: ComponentArrangement::Single { .. },
                ..
            } = &card.substrate
            else {
                return None;
            };
            if self.pack.card_has_miracle(*definition) {
                return None;
            }
        }
        let game = self.state.active_game_id();
        let flow = self.active_flow_id();
        let before_turn = self.active_flow().turn.clone();
        let after_turn =
            crate::game::turn::with_part(&before_turn, PhaseKind::Beginning, Some(StepKind::Draw))
                .ok()?;
        let turn_id = after_turn.turn;
        let mut prefix = Vec::with_capacity(2);
        self.push_turn_transition(&mut prefix, before_turn, after_turn);
        let before_usage = self.player(active)?.turn_usage.clone();
        let mut after_usage = before_usage.clone();
        after_usage
            .record(TurnUsageKind::Draw, CheckedI64::new(1))
            .ok()?;
        if self.pack.has_first_draw_exceptions() && !after_usage.drew_in_draw_step {
            after_usage.drew_in_draw_step = true;
        }
        let tracks_player_acts = self.pack.tracks_player_acts();

        let source = RulesSource::Rule(RuleTag(12));
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        let sba_source = RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE);

        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let next_revision = StateRevision(revision.0.checked_add(1)?);
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let mut cause = CauseRef::Command(meta.command_id);
        let mut parent = None;
        for kind in prefix {
            let event = boundary_event(journal.state(), source.clone(), cause, parent, kind);
            if let Err(error) = journal.stage_settled(&event, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(event.sequence);
            parent = Some(event.sequence);
            events.push(event);
        }
        let draw_kind = match crate::game::draw::next_card_event(
            journal.state(),
            &self.pack,
            &self.characteristic_rules,
            active,
        ) {
            Ok(Some(kind)) => kind,
            Ok(None) => return Some(faulted(crate::game::EngineFault::ZoneChange)),
            Err(error) => return Some(faulted(error)),
        };
        let drawn_id = match &draw_kind {
            MagicEventKind::CardsDrawn { cards, .. } => cards
                .transitions
                .first()
                .and_then(|t| t.successors.first())
                .map(|s| s.object.id)?,
            _ => return None,
        };
        let usage_event = boundary_event(
            journal.state(),
            source.clone(),
            cause,
            parent,
            MagicEventKind::TurnUsageChanged {
                game,
                player: active,
                before: before_usage,
                after: after_usage,
            },
        );
        if let Err(error) = journal.stage_settled(&usage_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        cause = CauseRef::Event(usage_event.sequence);
        parent = Some(usage_event.sequence);
        events.push(usage_event);

        let draw_event = boundary_event(journal.state(), source, cause, parent, draw_kind);
        if let Err(error) = journal.stage_settled(&draw_event, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        cause = CauseRef::Event(draw_event.sequence);
        parent = Some(draw_event.sequence);
        events.push(draw_event);

        let mut draw_obs = smallvec::SmallVec::<[HistoryObservation; 2]>::new();
        if tracks_player_acts {
            draw_obs.push(HistoryObservation {
                flow,
                turn: turn_id,
                kind: HistoryObservationKind::Tallied {
                    player: active,
                    tally: PlayerTally::CardDrawn,
                    amount: GameInt::new(1),
                },
            });
        }
        draw_obs.push(HistoryObservation {
            flow,
            turn: turn_id,
            kind: HistoryObservationKind::CardsDrawn {
                player: active,
                cards: vec![Some(ObjectReference::Live(drawn_id))],
            },
        });
        if let Some(history_kind) = plan_history_events(journal.state(), game, &draw_obs) {
            let history_event =
                boundary_event(journal.state(), history_source, cause, parent, history_kind);
            if let Err(error) = journal.stage_settled(&history_event, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(history_event.sequence);
            parent = Some(history_event.sequence);
            events.push(history_event);
        }

        let before_priority = journal
            .state()
            .active_flow_context()
            .expect("active flow")
            .flow()
            .priority
            .clone();
        let after_priority = PriorityState::Window {
            holder: active,
            started_with: active,
            passed: Vec::new(),
            revision: next_revision,
        };
        if before_priority != after_priority {
            let priority_event = boundary_event(
                journal.state(),
                sba_source,
                cause,
                parent,
                MagicEventKind::PriorityChanged {
                    game,
                    flow,
                    before: before_priority,
                    after: after_priority,
                },
            );
            if let Err(error) = journal.stage_settled(&priority_event, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            events.push(priority_event);
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return Some(faulted(event_apply(error)));
        }
        Some(self.accept_events(meta, revision, events))
    }

    /// Direct fast path for a settled end-of-turn transition
    /// (End -> Cleanup -> Untap -> Upkeep) with no hand-size discard,
    /// no creature damage to clear, no floating mana, and no stun counters.
    pub(in crate::game) fn try_commit_settled_turn_advance(
        &mut self,
        meta: MagicCommandMeta,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            HistoryObservation, HistoryObservationKind, PhaseKind, PriorityState, StepKind, TurnId,
            TurnPlayer, ZoneKind, battlefield_trigger_bits,
        };
        use vizier_core::StateRevision;

        let forbidden = battlefield_trigger_bits::STEP_OR_PHASE
            | battlefield_trigger_bits::STATE_TRIGGER
            | battlefield_trigger_bits::OTHER;
        if !self.settled_single_game_with_triggers(forbidden, false)
            || self.active_flow().turn.schedule.is_some()
            || self.active_flow().turn.step != Some(StepKind::End)
            || self.has_expirable_object_designations()
            || self.has_live_non_battlefield_step_triggers()
            || self.state.active_instance().day_night != crate::state::DayNight::Neither
            || !self
                .state
                .active_instance()
                .players
                .values()
                .all(|player| player.mana.is_empty())
            || crate::game::turn::requires_turn_start_capture(&self.state, &self.pack)
        {
            return None;
        }
        let current_active = self.active_player()?;
        if self
            .objects_in(self.location(ZoneKind::Hand, Some(current_active)))
            .len()
            > 7
        {
            return None;
        }
        let game = self.state.active_game_id();
        let flow = self.active_flow_id();
        let ring = &self.active_game().player_ring;
        if ring.len() < 2
            || !ring
                .iter()
                .all(|player| crate::state::player_is_playing(&self.state, game, *player))
        {
            return None;
        }
        let before_turn = self.active_flow().turn.clone();
        let normal_index = ring
            .iter()
            .position(|player| *player == before_turn.normal_turn_player)?;
        let next = ring[(normal_index + 1) % ring.len()];

        let ts = self.state.next_timestamp;
        let untaps = self.settled_turn_untaps(next, ts)?;

        let turn_id = TurnId(before_turn.turn.0.checked_add(1)?);
        let ordinal = before_turn.ordinal.checked_add(1)?;
        let cleanup_turn =
            crate::game::turn::with_part(&before_turn, PhaseKind::Ending, Some(StepKind::Cleanup))
                .ok()?;
        let mut untap_turn = crate::game::turn::with_part(
            &cleanup_turn,
            PhaseKind::Beginning,
            Some(StepKind::Untap),
        )
        .ok()?;
        untap_turn.turn = turn_id;
        untap_turn.ordinal = ordinal;
        untap_turn.started_at = ts;
        std::sync::Arc::make_mut(&mut untap_turn.player_turn_starts).insert(next, ts);
        untap_turn.player = TurnPlayer::Active(next);
        untap_turn.normal_turn_player = next;
        untap_turn.cleanup_iteration = 0;
        untap_turn.past_second_main = false;
        let mut upkeep_turn =
            crate::game::turn::with_part(&untap_turn, PhaseKind::Beginning, Some(StepKind::Upkeep))
                .ok()?;
        upkeep_turn.record_upkeep_start(ts);

        let mut usage_resets = Vec::with_capacity(self.active_game().players.len());
        self.reset_turn_facts(turn_id, &mut usage_resets);

        let ending_turn = cleanup_turn.turn;
        let ending_player = cleanup_turn.player.id();
        let source = RulesSource::Rule(crate::game::turn::TURN_ADVANCE);
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        let sba_source = RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE);

        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let next_revision = StateRevision(revision.0.checked_add(1)?);
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);

        // 1. End -> Cleanup
        let e1 = boundary_event(
            journal.state(),
            source.clone(),
            CauseRef::Command(meta.command_id),
            None,
            MagicEventKind::TurnChanged {
                game,
                flow,
                before: before_turn,
                after: cleanup_turn.clone(),
            },
        );
        if let Err(error) = journal.stage_settled(&e1, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let mut cause = CauseRef::Event(e1.sequence);
        let mut parent = Some(e1.sequence);
        events.push(e1);

        // 2. Cleanup -> Untap (starts next turn)
        let e2 = boundary_event(
            journal.state(),
            source.clone(),
            cause,
            parent,
            MagicEventKind::TurnChanged {
                game,
                flow,
                before: cleanup_turn,
                after: untap_turn.clone(),
            },
        );
        if let Err(error) = journal.stage_settled(&e2, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        cause = CauseRef::Event(e2.sequence);
        parent = Some(e2.sequence);
        events.push(e2);

        // 3. TurnBegan (+ optional TurnsBegunInGame) history observation
        let mut turn_obs = smallvec::SmallVec::<[HistoryObservation; 2]>::new();
        turn_obs.push(HistoryObservation {
            flow,
            turn: turn_id,
            kind: HistoryObservationKind::TurnBegan {
                ending: ending_turn,
                player: ending_player,
            },
        });
        if let Some(fact) = crate::game::player_facts::turn_began(&self.pack, flow, turn_id, next) {
            turn_obs.push(fact);
        }
        if let Some(history_kind) = plan_history_events(journal.state(), game, &turn_obs) {
            let h = boundary_event(journal.state(), history_source, cause, parent, history_kind);
            if let Err(error) = journal.stage_settled(&h, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(h.sequence);
            parent = Some(h.sequence);
            events.push(h);
        }

        // 4. Untap permanents
        for untap in untaps {
            let e = boundary_event(journal.state(), source.clone(), cause, parent, untap);
            if let Err(error) = journal.stage_settled(&e, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(e.sequence);
            parent = Some(e.sequence);
            events.push(e);
        }

        // 5. Reset per-player turn usage
        for reset in usage_resets {
            let e = boundary_event(journal.state(), source.clone(), cause, parent, reset);
            if let Err(error) = journal.stage_settled(&e, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            cause = CauseRef::Event(e.sequence);
            parent = Some(e.sequence);
            events.push(e);
        }

        // 6. Untap -> Upkeep
        let e_upkeep = boundary_event(
            journal.state(),
            source,
            cause,
            parent,
            MagicEventKind::TurnChanged {
                game,
                flow,
                before: untap_turn,
                after: upkeep_turn,
            },
        );
        if let Err(error) = journal.stage_settled(&e_upkeep, &mut combined_change) {
            return Some(faulted(event_apply(error)));
        }
        cause = CauseRef::Event(e_upkeep.sequence);
        parent = Some(e_upkeep.sequence);
        events.push(e_upkeep);

        // 7. Upkeep priority window
        let before_priority = journal
            .state()
            .active_flow_context()
            .expect("active flow")
            .flow()
            .priority
            .clone();
        let after_priority = PriorityState::Window {
            holder: next,
            started_with: next,
            passed: Vec::new(),
            revision: next_revision,
        };
        if before_priority != after_priority {
            let e_prio = boundary_event(
                journal.state(),
                sba_source,
                cause,
                parent,
                MagicEventKind::PriorityChanged {
                    game,
                    flow,
                    before: before_priority,
                    after: after_priority,
                },
            );
            if let Err(error) = journal.stage_settled(&e_prio, &mut combined_change) {
                return Some(faulted(event_apply(error)));
            }
            events.push(e_prio);
        }

        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return Some(faulted(event_apply(error)));
        }
        Some(self.accept_events(meta, revision, events))
    }

    /// Collect untaps only when cleanup and stun replacement need no work.
    fn settled_turn_untaps(
        &self,
        next: vizier_core::PlayerId,
        ts: crate::state::Timestamp,
    ) -> Option<Vec<MagicEventKind>> {
        use crate::state::{ObjectRole, ZoneKind};
        use vizier_core::CheckedI64;
        let mut untaps = Vec::new();
        for &object in self.objects_in(self.location(ZoneKind::Battlefield, None)) {
            let state = self.state.objects().get(object)?;
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            if permanent.damage.marked != CheckedI64::ZERO {
                return None;
            }
            if !permanent.phased_out && permanent.tapped && permanent.base_controller == next {
                if !state.counters.is_empty() {
                    return None;
                }
                let mut after = permanent.clone();
                after.set_tapped(false, ts);
                untaps.push(MagicEventKind::PermanentChanged {
                    object,
                    before: permanent.clone(),
                    after,
                    tapped_by: None,
                });
            }
        }

        Some(untaps)
    }
}

fn isolated_phase_history_observation(
    state: &MagicState,
    kind: &MagicEventKind,
    tracks_player_acts: bool,
    watches_happenings: bool,
) -> Option<(
    crate::state::GameInstanceId,
    crate::state::HistoryObservation,
)> {
    use crate::state::{
        GameInt, HistoryObservation, HistoryObservationKind, PlayerTally, StepKind,
    };
    if tracks_player_acts
        && let MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        } = kind
        && before.turn == after.turn
        && before.step_ordinal != after.step_ordinal
    {
        let tally = match after.step {
            Some(StepKind::BeginningOfCombat) => PlayerTally::CombatPhaseBegun,
            Some(StepKind::End) => PlayerTally::EndStepBegun,
            _ => return None,
        };
        return Some((
            *game,
            HistoryObservation {
                flow: *flow,
                turn: after.turn,
                kind: HistoryObservationKind::Tallied {
                    player: after.player.id(),
                    tally,
                    amount: GameInt::new(1),
                },
            },
        ));
    }
    if watches_happenings
        && let MagicEventKind::CombatChanged {
            game,
            flow,
            after: None,
            ..
        } = kind
    {
        let turn = state.active_or_enclosing_flow(*game)?.flow().turn.turn;
        return Some((
            *game,
            HistoryObservation {
                flow: *flow,
                turn,
                kind: HistoryObservationKind::CombatEnded,
            },
        ));
    }
    None
}

fn plan_single_history_event(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    obs: &crate::state::HistoryObservation,
) -> Option<MagicEventKind> {
    plan_history_events(state, game, std::slice::from_ref(obs))
}

fn plan_history_events(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    obs: &[crate::state::HistoryObservation],
) -> Option<MagicEventKind> {
    let current = &state.instances.get(game)?.rules_history;
    match current.plan_append(obs) {
        Ok(Some(added)) => {
            (!added.is_empty()).then_some(MagicEventKind::RulesHistoryAppended { game, added })
        }
        Ok(None) => {
            let before = current.clone();
            let mut after = before.clone();
            for item in obs {
                after.observe(item).ok()?;
            }
            (!std::sync::Arc::ptr_eq(&after.facts, &before.facts) && after != before).then_some(
                MagicEventKind::RulesHistoryChanged {
                    game,
                    before,
                    after,
                },
            )
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::MagicCommand;
    use crate::state::{
        DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, TypedValue,
    };
    use vizier_core::{ActorId, ClientCommandId, PlayerId};

    #[test]
    fn handoff_matches_checked_and_obeys_non_effect_deadlines() {
        let mut engine = super::super::super::tests::buffer_engine();
        engine.set_work_budget(1).unwrap();
        engine.set_execution_mode(ExecutionMode::Production);
        let mut checked = engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::PassPriority);
        assert_eq!(outcome, checked.submit(meta, MagicCommand::PassPriority));
        assert_eq!(engine.state, checked.state);
        assert_eq!(engine.batches(), checked.batches());
        assert_eq!(engine.submit(meta, MagicCommand::PassPriority), outcome);
        assert_eq!(engine.batches(), checked.batches());
        let MagicOutcome::Committed(batch) = outcome else {
            panic!("expected priority handoff")
        };
        assert_eq!(batch.events.len(), 1);
        let kind = &batch.events[0].kind;
        assert!(!engine.pack.has_state_triggers());
        assert!(isolated(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            kind
        ));
        let mark = DesignationState {
            id: DesignationOccurrenceId(1),
            kind: DesignationKindId(991),
            slot: 1,
            value: TypedValue::Integer(1_i64.into()),
            source: RulesSource::Rule(RuleTag(991)),
            created_at: engine.state.next_timestamp,
            duration: Duration::UntilEvent(engine.state.next_event),
        };
        let game = engine.state.active_game_id();
        engine
            .state
            .instances
            .get_mut(game)
            .unwrap()
            .designations
            .push(mark);
        assert!(!isolated(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            kind
        ));
    }

    #[test]
    fn settled_mana_tap_matches_checked_and_falls_back() {
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let mountain = pack.id_for_name("Mountain").expect("Mountain");
        let mut engine = MagicEngine::new_puzzle(
            vizier_core::MatchId(*b"mana-tap-fast-01"),
            [7; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards: vec![crate::PuzzleCard {
                    definition: mountain,
                    owner: PlayerId(1),
                    zone: crate::state::ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .expect("engine");
        engine.set_execution_mode(ExecutionMode::Production);
        let tap = *engine
            .available_priority_mana_abilities(PlayerId(1))
            .first()
            .expect("Mountain mana ability");
        let mut checked = engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        // Verify the fast path actually accepts this settled land tap.
        let mut probe = engine.clone();
        assert!(probe.try_commit_settled_mana_tap(meta, tap).is_some());

        let fast_outcome =
            engine.submit(meta, MagicCommand::ActivateManaAbility { activation: tap });
        let checked_outcome =
            checked.submit(meta, MagicCommand::ActivateManaAbility { activation: tap });
        assert_eq!(fast_outcome, checked_outcome);
        assert_eq!(engine.state, checked.state);
        assert_eq!(engine.batches(), checked.batches());
        assert_eq!(
            engine.state.canonical_hash(),
            checked.state.canonical_hash()
        );
        let MagicOutcome::Committed(batch) = fast_outcome else {
            panic!("expected committed mana tap");
        };
        assert_eq!(batch.events.len(), 3);

        // Already tapped Mountain falls back and rejects identically.
        let retry_meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(2),
            player: PlayerId(1),
            actor: ActorId(101),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        assert!(probe.try_commit_settled_mana_tap(retry_meta, tap).is_none());
        assert_eq!(
            engine.submit(
                retry_meta,
                MagicCommand::ActivateManaAbility { activation: tap }
            ),
            checked.submit(
                retry_meta,
                MagicCommand::ActivateManaAbility { activation: tap }
            )
        );
    }

    #[test]
    fn settled_land_phase_draw_and_turn_advance_match_checked() {
        fn step(
            engine: &mut MagicEngine,
            checked: &mut MagicEngine,
            next_id: &mut u64,
            player: PlayerId,
            cmd: MagicCommand,
        ) {
            let meta = MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(*next_id),
                player,
                actor: ActorId(100 + u64::from(player.0)),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::Player,
            };
            *next_id += 1;
            let fast = engine.submit(meta, cmd.clone());
            let slow = checked.submit(meta, cmd);
            assert_eq!(fast, slow, "outcome mismatch at cmd {}", *next_id - 1);
            assert_eq!(
                engine.state,
                checked.state,
                "state mismatch at cmd {}",
                *next_id - 1
            );
            assert_eq!(
                engine.batches(),
                checked.batches(),
                "batches mismatch at cmd {}",
                *next_id - 1
            );
            assert_eq!(
                engine.state.canonical_hash(),
                checked.state.canonical_hash()
            );
        }

        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/vertical-slice.jsonl"
        )))
        .expect("pack");
        let mountain = pack.id_for_name("Mountain").expect("Mountain");
        let forest = pack.id_for_name("Forest").expect("Forest");
        let mut engine = MagicEngine::new_puzzle(
            vizier_core::MatchId(*b"settled-turn-001"),
            [9; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    crate::PuzzleCard {
                        definition: mountain,
                        owner: PlayerId(1),
                        zone: crate::state::ZoneKind::Hand,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                    crate::PuzzleCard {
                        definition: mountain,
                        owner: PlayerId(1),
                        zone: crate::state::ZoneKind::Library,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                    crate::PuzzleCard {
                        definition: forest,
                        owner: PlayerId(2),
                        zone: crate::state::ZoneKind::Battlefield,
                        tapped: true,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                    crate::PuzzleCard {
                        definition: forest,
                        owner: PlayerId(2),
                        zone: crate::state::ZoneKind::Library,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                ],
            },
        )
        .expect("engine");
        engine.set_execution_mode(ExecutionMode::Production);
        let mut checked = engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);

        let mut next_id = 1_u64;
        // 1. Play a Mountain from hand (exercises try_commit_settled_land_play).
        let land_in_hand = *engine
            .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(PlayerId(1))))
            .first()
            .expect("land in hand");
        assert!(engine.settled_single_game());
        step(
            &mut engine,
            &mut checked,
            &mut next_id,
            PlayerId(1),
            MagicCommand::PlayLand {
                object: land_in_hand,
            },
        );

        // 2. Pass through PrecombatMain -> BeginningOfCombat -> DeclareAttackers
        //    -> EndOfCombat -> PostcombatMain -> End -> Turn 2 (untaps P2 Forest)
        //    -> Upkeep -> Draw (P2 draws) -> PrecombatMain.
        for _ in 0..24 {
            let turn = engine.active_flow().turn.clone();
            if turn.turn.0 >= 2 && turn.phase == crate::state::PhaseKind::PrecombatMain {
                break;
            }
            if let Some(holder) = engine.priority_holder() {
                step(
                    &mut engine,
                    &mut checked,
                    &mut next_id,
                    holder,
                    MagicCommand::PassPriority,
                );
            } else if turn.step == Some(crate::state::StepKind::DeclareAttackers) {
                let active = engine.active_player().expect("active");
                step(
                    &mut engine,
                    &mut checked,
                    &mut next_id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender: PlayerId(if active.0 == 1 { 2 } else { 1 }),
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    },
                );
            }
        }
        assert!(engine.active_flow().turn.turn.0 >= 2);
        assert_eq!(
            engine.active_flow().turn.phase,
            crate::state::PhaseKind::PrecombatMain
        );
    }
}
