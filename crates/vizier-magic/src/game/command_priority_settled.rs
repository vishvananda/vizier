//! Settled single-game boundary plan fast path for simple spell casts,
//! resolutions, and simple single-ability zone-change triggers.
use super::{
    MAXIMUM_EVENT_TRANSACTION_ENTRIES, boundary_event, event_apply, faulted,
    snapshot_settled_damage_observations, stage_settled_control_acquisition,
    stage_settled_damage_observations, stage_settled_priority_window, transaction,
};
use crate::CardPack;
use crate::game::{MagicCommandMeta, MagicEngine, MagicOutcome, search_history, trigger_placement};
use crate::state::{CauseRef, MagicEventKind, RulesSource};

struct SettledBoundaryContext<'a> {
    pack: &'a CardPack,
    characteristic_rules: &'a crate::state::CharacteristicRules,
    queries: crate::game::query_environment::RulesEnvironment<'a>,
    game: crate::state::GameInstanceId,
    excess: &'a crate::game::turn_history::Excess,
    empty_excess: &'a crate::game::turn_history::Excess,
    history_source: &'a RulesSource,
    observe_zone_triggers: bool,
}

#[expect(
    clippy::too_many_arguments,
    reason = "stages one settled boundary event together with its history, observations, and triggers"
)]
fn stage_settled_boundary_event(
    ctx: &SettledBoundaryContext<'_>,
    journal: &mut crate::state::EventTransaction<'_>,
    event_source: &RulesSource,
    kind: MagicEventKind,
    completed_cast: Option<vizier_core::ObjectId>,
    cause: &mut CauseRef,
    parent: &mut Option<vizier_core::EventSeq>,
    combined_change: &mut crate::state::MemoChange,
    events: &mut Vec<crate::state::CommittedEvent>,
    observed_triggers: &mut Vec<crate::game::triggers::ObservedTrigger>,
) -> Result<(), crate::EngineFault> {
    let is_damage = matches!(kind, MagicEventKind::DamageDealt(_));
    let skip_history = matches!(
        kind,
        MagicEventKind::PriorityChanged { .. }
            | MagicEventKind::ObjectDesignationsChanged { .. }
            | MagicEventKind::ManaChanged { .. }
            | MagicEventKind::StackResolvingChanged { after: None, .. }
    );
    let damage_snapshot = snapshot_settled_damage_observations(
        journal.state(),
        ctx.pack,
        ctx.characteristic_rules,
        event_source,
        &kind,
    )?;
    let mut dep_limits = if ctx.observe_zone_triggers
        && let MagicEventKind::ZoneChanged(batch) = &kind
    {
        Some(crate::game::triggers::DepartureLimits::snapshot(
            journal.state(),
            ctx.queries,
            batch,
        )?)
    } else {
        None
    };
    let event = boundary_event(journal.state(), event_source.clone(), *cause, *parent, kind);
    journal
        .stage_settled(&event, combined_change)
        .map_err(event_apply)?;
    *cause = CauseRef::Event(event.sequence);
    *parent = Some(event.sequence);
    if let (Some(dep), MagicEventKind::ZoneChanged(batch)) = (dep_limits.as_mut(), &event.kind) {
        let removals = crate::game::triggers::collect_zone_triggers(
            journal.state(),
            ctx.queries,
            batch,
            event.sequence,
            None,
            observed_triggers,
            dep,
        )?;
        debug_assert!(removals.is_empty());
    }
    let damage_obs = if is_damage {
        stage_settled_damage_observations(
            journal,
            event_source,
            damage_snapshot,
            cause,
            parent,
            combined_change,
        )?
    } else {
        Vec::new()
    };
    let acquired_events = if ctx.pack.tracks_control_acquisition()
        && *event_source != RulesSource::Rule(crate::game::puzzle::SETUP_RULE)
        && let MagicEventKind::ZoneChanged(batch) = &event.kind
    {
        stage_settled_control_acquisition(journal, ctx.game, batch, cause, parent, combined_change)?
    } else {
        Vec::new()
    };
    let history = if skip_history {
        Vec::new()
    } else {
        let ex = if is_damage {
            ctx.excess
        } else {
            ctx.empty_excess
        };
        crate::game::turn_history::record(
            journal.state(),
            ctx.pack,
            ctx.characteristic_rules,
            (&event.kind, ex),
            false,
        )?
    };
    let cast_usage =
        if let (MagicEventKind::ZoneChanged(batch), Some(card)) = (&event.kind, completed_cast) {
            crate::game::cast_origin::recorded_cast(journal.state(), ctx.queries, batch, card)?
        } else {
            None
        };
    events.push(event);
    events.extend(damage_obs);
    events.extend(acquired_events);
    stage_settled_history(
        ctx,
        journal,
        history,
        cause,
        parent,
        combined_change,
        events,
    )?;
    if let Some(usage_kind) = cast_usage {
        let u = boundary_event(
            journal.state(),
            event_source.clone(),
            *cause,
            *parent,
            usage_kind,
        );
        journal
            .stage_settled(&u, combined_change)
            .map_err(event_apply)?;
        *cause = CauseRef::Event(u.sequence);
        *parent = Some(u.sequence);
        // The ordinary commit queues cast usage as a separate event.
        // Its spell count supplies the game total after the zone change.
        let usage_history = crate::game::turn_history::record(
            journal.state(),
            ctx.pack,
            ctx.characteristic_rules,
            (&u.kind, ctx.empty_excess),
            false,
        )?;
        events.push(u);
        stage_settled_history(
            ctx,
            journal,
            usage_history,
            cause,
            parent,
            combined_change,
            events,
        )?;
    }
    Ok(())
}

fn stage_settled_history(
    ctx: &SettledBoundaryContext<'_>,
    journal: &mut crate::state::EventTransaction<'_>,
    history: Vec<MagicEventKind>,
    cause: &mut CauseRef,
    parent: &mut Option<vizier_core::EventSeq>,
    combined_change: &mut crate::state::MemoChange,
    events: &mut Vec<crate::state::CommittedEvent>,
) -> Result<(), crate::EngineFault> {
    for history_kind in history {
        let h = boundary_event(
            journal.state(),
            ctx.history_source.clone(),
            *cause,
            *parent,
            history_kind,
        );
        journal
            .stage_settled(&h, combined_change)
            .map_err(event_apply)?;
        *cause = CauseRef::Event(h.sequence);
        *parent = Some(h.sequence);
        events.push(h);
    }
    Ok(())
}

impl MagicEngine {
    fn settled_entering_permanent_is_plain(&self, object: &crate::state::ObjectState) -> bool {
        use crate::state::{CardSubstrate, ComponentArrangement, ObjectRole};
        let ObjectRole::Permanent(perm) = &object.role else {
            return false;
        };
        if perm.phased_out
            || !perm.damage.deathtouch_sources.is_empty()
            || !object.counters.is_empty()
            || object
                .designations
                .iter()
                .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return false;
        }
        let Some(card) = object.representation.card_like() else {
            return false;
        };
        if card.copy.is_some() || card.face.face_down.is_some() || card.face.cast_method.is_some() {
            return false;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return false;
        };
        let catalog = self.pack.catalog();
        if catalog.card(*definition).is_none_or(|c| c.faces.len() != 1) {
            return false;
        }
        let Some(face) = catalog.face(card.face.face) else {
            return false;
        };
        let legend = self
            .pack
            .supertype_id(vizier_content_magic::Supertype::Legendary);
        let world = self
            .pack
            .supertype_id(vizier_content_magic::Supertype::World);
        if legend.is_some_and(|l| face.type_line.supertypes.contains(&l))
            || world.is_some_and(|w| face.type_line.supertypes.contains(&w))
            || self
                .pack
                .aura_subtype()
                .is_some_and(|a| face.type_line.subtypes.contains(&a))
            || self
                .pack
                .saga_subtype()
                .is_some_and(|s| face.type_line.subtypes.contains(&s))
            || self
                .pack
                .planeswalker_type()
                .is_some_and(|p| face.type_line.card_types.contains(&p))
            || crate::game::battle::is_battle(&self.pack, &face.type_line)
            || !face.keywords.is_empty()
            || !face.abilities.iter().all(|id| {
                catalog.ability(*id).is_some_and(|a| {
                    a.programs.continuous.is_empty()
                        && a.programs.replacement.is_none()
                        && a.trigger.is_none()
                })
            })
        {
            return false;
        }
        if self
            .pack
            .creature_type()
            .is_some_and(|c| face.type_line.card_types.contains(&c))
        {
            matches!(face.toughness, Some(vizier_content_magic::NumberExpr::Constant(t)) if t > 0)
        } else {
            true
        }
    }

    fn settled_boundary_event_supported(
        &self,
        event: &MagicEventKind,
        battlefield: crate::state::ObjectLocation,
        stack: crate::state::ObjectLocation,
        bf_transitions: &mut usize,
        has_damage: &mut bool,
    ) -> bool {
        let game = self.state.active_game_id();
        match event {
            MagicEventKind::PermanentChanged { before, after, .. } => {
                before.base_controller == after.base_controller
                    && before.phased_out == after.phased_out
                    && before.damage == after.damage
            }
            MagicEventKind::ManaChanged { .. }
            | MagicEventKind::StackResolvingChanged { .. }
            | MagicEventKind::TurnUsageChanged { .. }
            | MagicEventKind::PriorityChanged { .. } => true,
            MagicEventKind::ObjectCreated { object, .. } => {
                object.game == game
                    && object.location == stack
                    && matches!(object.role, crate::state::ObjectRole::StackAbility(_))
            }
            MagicEventKind::ObjectDesignationsChanged { before, after, .. } => after
                .iter()
                .all(|d| self.characteristic_rules.history_only(d.kind) || before.contains(d)),
            MagicEventKind::DamageDealt(damage) => {
                *has_damage = true;
                damage.results.is_empty()
                    && damage.prevention.is_empty()
                    && damage
                        .assignments
                        .iter()
                        .all(|a| !a.deathtouch && a.infect.is_none() && a.exceptions.is_empty())
                    && self.rules_query().has_vanilla_combat_battlefield()
            }
            MagicEventKind::EffectCreated(effect) => {
                crate::state::is_nonnegative_pure_layer7_pt_effect(
                    &self.state,
                    game,
                    effect,
                    &self.characteristic_rules,
                )
            }
            MagicEventKind::ZoneChanged(batch) => {
                if batch.game != game
                    || !batch.relations.is_empty()
                    || batch.entry_attachment.is_some()
                {
                    return false;
                }
                for transition in &batch.transitions {
                    if !matches!(
                        transition.reason,
                        crate::state::ZoneMoveReason::Ordinary
                            | crate::state::ZoneMoveReason::Sacrifice
                    ) {
                        return false;
                    }
                    let mut touches_bf = transition.from.location == battlefield;
                    for successor in &transition.successors {
                        if successor.to.location == battlefield {
                            touches_bf = true;
                            if !self.settled_entering_permanent_is_plain(&successor.object) {
                                return false;
                            }
                        }
                    }
                    if touches_bf {
                        *bf_transitions += 1;
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn settled_boundary_request_supported(
        &self,
        request: &crate::state::ZoneChangeRequest,
        battlefield: crate::state::ObjectLocation,
        bf_transitions: &mut usize,
    ) -> bool {
        use crate::state::{ObjectRole, ZoneDestination, ZoneMoveReason};
        if !matches!(
            request.reason,
            ZoneMoveReason::Ordinary | ZoneMoveReason::Sacrifice
        ) || request.resolved_epic
            || request.graveyard_cast_grant.is_some()
            || request.used_rule.is_some()
            || request.entry_host.is_some()
            || request.entry_host_among.is_some()
            || request.exiled_with.is_some()
            || request.exile_body.is_some()
            || request.library_placement.is_some()
            || request
                .entering_designations
                .iter()
                .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return false;
        }
        let Some(obj) = self.state.objects().get(request.object) else {
            return false;
        };
        if obj.location == battlefield {
            *bf_transitions += 1;
        }
        match &request.destination {
            ZoneDestination::Move {
                game,
                location,
                role,
                ..
            } => {
                if *game != self.state.active_game_id() {
                    return false;
                }
                if *location == battlefield || matches!(role.as_ref(), ObjectRole::Permanent(_)) {
                    *bf_transitions += 1;
                    return false;
                }
                let dest_kind = self
                    .active_game()
                    .regions
                    .get(location.region)
                    .map(|r| r.kind);
                if matches!(
                    dest_kind,
                    None | Some(
                        crate::state::ZoneKind::Hand
                            | crate::state::ZoneKind::Library
                            | crate::state::ZoneKind::Exile
                    )
                ) {
                    return false;
                }
                true
            }
            ZoneDestination::Retire => {
                obj.location == self.location(crate::state::ZoneKind::Stack, None)
                    && matches!(obj.role, ObjectRole::StackAbility(_))
            }
        }
    }

    fn settled_simple_zone_change_trigger_ready(&self) -> bool {
        let game = self.state.active_game_id();
        let catalog = self.pack.catalog();
        if !self.state.has_simple_zone_change_triggers_only(
            game,
            catalog,
            &self.characteristic_rules,
        ) {
            return false;
        }
        if self.stack_objects().iter().any(|&obj| {
            self.state.objects().get(obj).is_some_and(|st| {
                let crate::state::ObjectRole::StackAbility(ability) = &st.role else {
                    return false;
                };
                catalog
                    .ability(ability.definition)
                    .is_none_or(|def| def.programs.event_body.is_some())
            })
        }) {
            return false;
        }
        if crate::state::verifying_memos() {
            let Some(sources) =
                self.state
                    .non_pt_observer_candidates(game, catalog, &self.characteristic_rules)
            else {
                panic!("cached simple_zone_change_triggers_only disagreed: missing candidates");
            };
            let mut zone_change_abilities = 0_usize;
            for id in sources {
                let Some((face, _)) = self.rules_query().plain_static_free_face(id) else {
                    panic!("cached simple_zone_change_triggers_only disagreed: non-plain face");
                };
                for ability_id in &face.abilities {
                    let Some(ability) = catalog.ability(*ability_id) else {
                        panic!(
                            "cached simple_zone_change_triggers_only disagreed: missing ability"
                        );
                    };
                    let Some(trigger) = &ability.trigger else {
                        continue;
                    };
                    if trigger.event != vizier_content_magic::TriggerEventKind::ZoneChange {
                        continue;
                    }
                    assert!(
                        ability.kind == vizier_content_magic::AbilityKind::Triggered
                            && ability.targets.is_empty()
                            && ability.announcement_mode_choice().is_none()
                            && ability.trigger_rule.is_none()
                            && ability.programs.event_body.is_none()
                            && trigger.intervening_condition.is_none()
                            && trigger.observation_condition.is_none()
                            && vizier_content_magic::trigger_use_limit(ability).is_none(),
                        "cached simple_zone_change_triggers_only disagreed on trigger shape"
                    );
                    zone_change_abilities += 1;
                }
            }
            assert!(
                zone_change_abilities <= 1,
                "cached simple_zone_change_triggers_only disagreed on trigger count"
            );
        }
        true
    }

    fn plan_settled_boundary_sba(
        &self,
        plan: &crate::game::command::BoundaryPlan,
        run_sba: bool,
    ) -> Option<(
        std::collections::BTreeMap<vizier_core::ObjectId, i64>,
        Vec<vizier_core::ObjectId>,
        bool,
    )> {
        use crate::state::{ZoneKind, battlefield_trigger_bits as tb};
        if !plan.reveal_grants.is_empty()
            || !plan.payment_prefix.is_empty()
            || !plan.before_zone_change_batches.is_empty()
            || !plan.middle_zone_change_batches.is_empty()
            || !plan.post_middle.is_empty()
            || !plan.conditional_zone_moves.is_empty()
            || !plan.library_edits.is_empty()
            || !plan.draws.is_empty()
            || plan.lifelink.as_ref().is_some_and(|l| !l.is_empty())
            || !plan.ordered_draws.is_empty()
            || !plan.random_discards.is_empty()
            || !plan.post_zone_change_library_edits.is_empty()
            || (self.pack.has_mana_damage()
                && !plan.mana_activations.is_empty()
                && crate::game::mana_damage::has_damage(self, plan))
            || self.state.has_face_down_rule(
                crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
            )
        {
            return None;
        }
        let game = self.state.active_game_id();
        let battlefield = self.location(ZoneKind::Battlefield, None);
        let stack = self.location(ZoneKind::Stack, None);
        let mut bf_transitions = 0_usize;
        let mut has_damage = false;
        for event in plan.before.iter().chain(&plan.middle).chain(&plan.after) {
            if !self.settled_boundary_event_supported(
                event,
                battlefield,
                stack,
                &mut bf_transitions,
                &mut has_damage,
            ) {
                return None;
            }
        }
        for batch in &plan.zone_change_batches {
            for request in batch {
                if !self.settled_boundary_request_supported(
                    request,
                    battlefield,
                    &mut bf_transitions,
                ) {
                    return None;
                }
            }
        }
        let forbidden = tb::PERMANENT_TAP
            | tb::SPELL_OR_ABILITY
            | tb::WARD_OR_TARGET
            | tb::DAMAGE
            | tb::LIFE_CHANGE
            | tb::STATE_TRIGGER
            | tb::OTHER;
        let no_non_bf_triggers = self.state.has_no_non_battlefield_triggers(
            game,
            self.pack.catalog(),
            &self.characteristic_rules,
        );
        if crate::state::verifying_memos() && no_non_bf_triggers {
            assert!(
                !self.non_battlefield_cards_have(CardPack::card_has_non_battlefield_trigger),
                "cached has_no_non_battlefield_triggers disagreed with full scan"
            );
        }
        if !self.settled_single_game_with_triggers(forbidden, true, true)
            || !no_non_bf_triggers
            || crate::game::turn::in_opening_setup(&self.state)
            || !self.state.relations().is_empty()
        {
            return None;
        }
        let has_zone_trigger = self
            .rules_query()
            .battlefield_trigger_mask()
            .is_some_and(|m| m & tb::ZONE_CHANGE != 0);
        if !run_sba && has_damage {
            return None;
        }
        let (excess, dead) = if has_damage {
            if !self.state.no_other_state_based_candidates(
                game,
                crate::game::prepared::PREPARED_COPY,
                &self.characteristic_rules,
            ) {
                return None;
            }
            let all_events: Vec<MagicEventKind> = plan
                .before
                .iter()
                .chain(&plan.middle)
                .chain(&plan.after)
                .cloned()
                .collect();
            self.plan_settled_combat_damage_sba(&all_events)?
        } else {
            if (run_sba || bf_transitions > 0)
                && (!self.state.no_other_state_based_candidates(
                    game,
                    crate::game::prepared::PREPARED_COPY,
                    &self.characteristic_rules,
                ) || self.state.active_instance().players.values().any(|player| {
                    !matches!(
                        player.participation,
                        crate::state::PlayerParticipation::Playing
                    ) || player.life.get() <= 0
                        || player.failed_draw_attempts > 0
                        || !player.counters.is_empty()
                }) || !self.state.has_sba_safe_battlefield(
                    game,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                ))
            {
                return None;
            }
            (std::collections::BTreeMap::new(), Vec::new())
        };
        let total_bf_transitions = bf_transitions.saturating_add(dead.len());
        let observe_zone_triggers = if has_zone_trigger && total_bf_transitions > 0 {
            if total_bf_transitions > 1
                || !self.settled_simple_zone_change_trigger_ready()
                || crate::game::turn::opening_hands_pending(&self.state)
                || matches!(
                    self.active_game().status,
                    crate::state::GameInstanceStatus::Complete { .. }
                )
            {
                return None;
            }
            true
        } else {
            false
        };
        Some((excess, dead, observe_zone_triggers))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "enqueues and places simple observed zone-change triggers inside settled commit"
    )]
    fn stage_settled_observed_triggers(
        pack: &CardPack,
        characteristic_rules: &crate::state::CharacteristicRules,
        journal: &mut crate::state::EventTransaction<'_>,
        queries: crate::game::query_environment::RulesEnvironment<'_>,
        observed_triggers: Vec<crate::game::triggers::ObservedTrigger>,
        cause: &mut CauseRef,
        parent: &mut Option<vizier_core::EventSeq>,
        combined_change: &mut crate::state::MemoChange,
        events: &mut Vec<crate::state::CommittedEvent>,
    ) -> Result<(), crate::EngineFault> {
        let sba_source = RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE);
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        let empty_excess = crate::game::turn_history::Excess::new();
        let queued = crate::game::triggers::enqueue_triggers(journal.state(), observed_triggers)?;
        for kind in queued {
            let ev = boundary_event(journal.state(), sba_source.clone(), *cause, *parent, kind);
            journal
                .stage_settled(&ev, combined_change)
                .map_err(event_apply)?;
            *cause = CauseRef::Event(ev.sequence);
            *parent = Some(ev.sequence);
            events.push(ev);
        }
        loop {
            let mutations = trigger_placement::next_events(journal.state(), queries)?;
            if mutations.is_empty() {
                break;
            }
            for kind in mutations {
                let is_created = matches!(kind, MagicEventKind::ObjectCreated { .. });
                let ev = boundary_event(journal.state(), sba_source.clone(), *cause, *parent, kind);
                journal
                    .stage_settled(&ev, combined_change)
                    .map_err(event_apply)?;
                *cause = CauseRef::Event(ev.sequence);
                *parent = Some(ev.sequence);
                let history = if is_created {
                    crate::game::turn_history::record(
                        journal.state(),
                        pack,
                        characteristic_rules,
                        (&ev.kind, &empty_excess),
                        false,
                    )?
                } else {
                    Vec::new()
                };
                events.push(ev);
                for history_kind in history {
                    let h = boundary_event(
                        journal.state(),
                        history_source.clone(),
                        *cause,
                        *parent,
                        history_kind,
                    );
                    journal
                        .stage_settled(&h, combined_change)
                        .map_err(event_apply)?;
                    *cause = CauseRef::Event(h.sequence);
                    *parent = Some(h.sequence);
                    events.push(h);
                }
            }
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn verify_settled_boundary_plan(
        &self,
        expected: &mut Self,
        meta: MagicCommandMeta,
        source: &RulesSource,
        plan: &crate::game::command::BoundaryPlan,
        priority_holder: Option<vizier_core::PlayerId>,
    ) {
        let _ = expected.commit_replacement_plan_slow(
            meta,
            source.clone(),
            plan.clone(),
            priority_holder,
        );
        assert!(
            self.state.canonical_hash() == expected.state.canonical_hash(),
            "settled boundary plan disagreed with full commit_replacement_plan:\n  next_event: {:?} vs {:?}\n  chain: {:?} vs {:?}\n  history_len: {} vs {}\n  settled_history: {:?}\n  expected_history: {:?}\n  before: {:?}\n  zone_batches: {}",
            self.state.next_event,
            expected.state.next_event,
            self.state.event_chain_hash,
            expected.state.event_chain_hash,
            self.active_game().rules_history.facts.len(),
            expected.active_game().rules_history.facts.len(),
            self.active_game().rules_history.facts,
            expected.active_game().rules_history.facts,
            plan.before
                .iter()
                .map(std::mem::discriminant)
                .collect::<Vec<_>>(),
            plan.zone_change_batches.len(),
        );
    }

    /// Directly commits a simple spell cast or spell resolution `BoundaryPlan`
    /// via `stage_settled()`, bypassing `tx_stage_initial`, `stage_apply`,
    /// `stage_observe`, and full `sba_derive` when no triggers, replacements,
    /// or non-vanilla mechanics apply.
    pub(in crate::game) fn try_commit_settled_boundary_plan(
        &mut self,
        meta: MagicCommandMeta,
        source: &RulesSource,
        plan: &mut crate::game::command::BoundaryPlan,
        priority_holder: Option<vizier_core::PlayerId>,
    ) -> Option<MagicOutcome> {
        use crate::state::{
            ObjectRole, RegionPlacement, ZoneChangeContext, ZoneChangeRequest, ZoneKind,
        };
        let game = self.state.active_game_id();
        let (excess, dead_creatures, observe_zone_triggers) =
            self.plan_settled_boundary_sba(plan, priority_holder.is_some())?;
        let reference_engine = crate::state::verifying_memos().then(|| self.clone());
        let reference_plan = crate::state::verifying_memos().then(|| plan.clone());
        let plan_before = std::mem::take(&mut plan.before);
        let plan_middle = std::mem::take(&mut plan.middle);
        let plan_zone_change_batches = std::mem::take(&mut plan.zone_change_batches);
        let plan_after = std::mem::take(&mut plan.after);
        let history_source = RulesSource::Rule(crate::game::turn_history::RULES_HISTORY);
        let sba_source = RulesSource::Rule(crate::game::state_based::STATE_BASED_RULE);
        let empty_excess = crate::game::turn_history::Excess::new();
        self.invalidate_changed_commit_hash();
        let revision = self.state.revision;
        let next_revision = vizier_core::StateRevision(revision.0.checked_add(1)?);
        let mut journal = transaction(
            &mut self.state,
            MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let before_memo = journal.begin_settled();
        let mut combined_change = crate::state::MemoChange::Cursor;
        let mut events = search_history::take_event_buffer(self.execution_mode);
        let mut observed_triggers = Vec::new();
        let mut cause = CauseRef::Command(meta.command_id);
        let mut parent = None;
        let queries = crate::game::query_environment::RulesEnvironment::new(
            &self.pack,
            &self.characteristic_rules,
            self.cost_query_regions.as_deref(),
        );
        let ctx = SettledBoundaryContext {
            pack: &self.pack,
            characteristic_rules: &self.characteristic_rules,
            queries,
            game,
            excess: &excess,
            empty_excess: &empty_excess,
            history_source: &history_source,
            observe_zone_triggers,
        };
        for kind in plan_before.into_iter().chain(plan_middle) {
            if let Err(err) = stage_settled_boundary_event(
                &ctx,
                &mut journal,
                source,
                kind,
                None,
                &mut cause,
                &mut parent,
                &mut combined_change,
                &mut events,
                &mut observed_triggers,
            ) {
                return Some(faulted(err));
            }
        }
        for requests in &plan_zone_change_batches {
            if requests.is_empty() {
                continue;
            }
            let completed_cast = requests.iter().find(|r| r.completed_cast).map(|r| r.object);
            let Ok(batch) = crate::state::record_zone_changes(
                journal.state(),
                &ZoneChangeContext {
                    catalog: self.pack.catalog(),
                    characteristic_rules: &self.characteristic_rules,
                },
                requests,
            ) else {
                return Some(faulted(crate::EngineFault::ZoneChange));
            };
            if let Err(err) = stage_settled_boundary_event(
                &ctx,
                &mut journal,
                source,
                MagicEventKind::ZoneChanged(batch),
                completed_cast,
                &mut cause,
                &mut parent,
                &mut combined_change,
                &mut events,
                &mut observed_triggers,
            ) {
                return Some(faulted(err));
            }
        }
        for kind in plan_after {
            if let Err(err) = stage_settled_boundary_event(
                &ctx,
                &mut journal,
                source,
                kind,
                None,
                &mut cause,
                &mut parent,
                &mut combined_change,
                &mut events,
                &mut observed_triggers,
            ) {
                return Some(faulted(err));
            }
        }
        if !dead_creatures.is_empty() {
            let mut requests = Vec::with_capacity(dead_creatures.len());
            for dead in dead_creatures {
                let owner = crate::game::query::owner(journal.state(), dead)?;
                let graveyard =
                    crate::game::query::location(journal.state(), ZoneKind::Graveyard, Some(owner));
                requests.push(ZoneChangeRequest::move_to(
                    dead,
                    game,
                    graveyard,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                ));
            }
            let Ok(batch) = crate::state::record_zone_changes(
                journal.state(),
                &ZoneChangeContext {
                    catalog: self.pack.catalog(),
                    characteristic_rules: &self.characteristic_rules,
                },
                &requests,
            ) else {
                return Some(faulted(crate::EngineFault::ZoneChange));
            };
            if let Err(err) = stage_settled_boundary_event(
                &ctx,
                &mut journal,
                &sba_source,
                MagicEventKind::ZoneChanged(batch),
                None,
                &mut cause,
                &mut parent,
                &mut combined_change,
                &mut events,
                &mut observed_triggers,
            ) {
                return Some(faulted(err));
            }
            if journal
                .state()
                .active_flow_context()
                .is_ok_and(|f| f.flow().combat.is_some())
            {
                let cm_source =
                    RulesSource::Rule(crate::game::combat_membership::COMBAT_MEMBERSHIP_RULE);
                let cm_mutations = match crate::game::combat_membership::mutations(
                    journal.state(),
                    &self.pack,
                    &self.characteristic_rules,
                    &[game],
                ) {
                    Ok(list) => list,
                    Err(error) => return Some(faulted(error)),
                };
                for cm_kind in cm_mutations {
                    if let Err(err) = stage_settled_boundary_event(
                        &ctx,
                        &mut journal,
                        &cm_source,
                        cm_kind,
                        None,
                        &mut cause,
                        &mut parent,
                        &mut combined_change,
                        &mut events,
                        &mut observed_triggers,
                    ) {
                        return Some(faulted(err));
                    }
                }
            }
        }
        if !observed_triggers.is_empty()
            && let Err(err) = Self::stage_settled_observed_triggers(
                &self.pack,
                &self.characteristic_rules,
                &mut journal,
                queries,
                observed_triggers,
                &mut cause,
                &mut parent,
                &mut combined_change,
                &mut events,
            )
        {
            return Some(faulted(err));
        }
        if let Some(priority_holder) = priority_holder
            && let Err(err) = stage_settled_priority_window(
                &mut journal,
                game,
                sba_source,
                cause,
                parent,
                priority_holder,
                next_revision,
                &mut combined_change,
                &mut events,
            )
        {
            return Some(faulted(err));
        }
        if let Err(error) = journal.commit_settled(before_memo, combined_change) {
            return Some(faulted(event_apply(error)));
        }
        let outcome = self.accept_events(meta, revision, events);
        if let (Some(ref mut expected), Some(ref ref_plan)) = (reference_engine, reference_plan) {
            self.verify_settled_boundary_plan(expected, meta, source, ref_plan, priority_holder);
        }
        Some(outcome)
    }
}
