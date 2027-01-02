use vizier_content_magic::{
    PermanentType, StaticPlayerReference, StaticRestriction, TriggerCapture, UntapLimited,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId, StateRevision};

use super::boundary::BoundaryTransition;
use super::command::{BoundaryPlan, faulted, rejected};
use super::draw::DrawInstruction;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};
use crate::state::{
    BLOCKED_SINCE_UPKEEP_DESIGNATION, CombatStage, MagicEventKind, MagicTurnPart, ManaExpiry,
    ObjectReference, ObjectRole, PhaseKind, PriorityState, RuleTag, RulesSource, StepKind,
    TurnGrant, TurnId, TurnMachineState, TypedValue, ZoneKind,
};

pub(super) fn requires_turn_start_capture(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
) -> bool {
    let battlefield = super::query::location(state, ZoneKind::Battlefield, None);
    super::query::objects_in(state, battlefield)
        .iter()
        .filter_map(|source| state.objects().get(*source))
        .filter(|object| {
            matches!(
                object.role,
                ObjectRole::Permanent(ref permanent) if !permanent.phased_out
            )
        })
        .filter_map(super::trigger_reference::card_definition)
        .flat_map(|definition| pack.step_or_phase_trigger_definitions(definition))
        .any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger
                    .captures
                    .contains(&TriggerCapture::ActivePlayerUntappedLandsAtTurnStart)
            })
        })
}

pub(super) fn untapped_land_count(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    player: PlayerId,
) -> Result<CheckedI64, EngineFault> {
    let Some(land) = pack
        .catalog()
        .registries
        .card_types
        .id_for(PermanentType::Land.oracle_name())
    else {
        return Ok(CheckedI64::ZERO);
    };
    let battlefield = super::query::location(state, ZoneKind::Battlefield, None);
    let mut count = 0_i64;
    for object in super::query::objects_in(state, battlefield) {
        let Some(object_state) = state.objects().get(*object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object_state.role else {
            continue;
        };
        if permanent.tapped || permanent.phased_out {
            continue;
        }
        let current = crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player) && current.type_line.card_types.contains(&land) {
            count = count.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(CheckedI64::new(count))
}

pub(super) fn push_extra_turn(
    turn: &mut TurnMachineState,
    source: ObjectReference,
    player: PlayerId,
    created_at: crate::state::Timestamp,
) {
    turn.schedule_mut().upcoming_turns.push_front(TurnGrant {
        player,
        source: Some(source),
        created_at,
    });
}

/// Adds an extra turn that the player takes after their next turn. Such a
/// turn is not taken as the next one.
pub(super) fn push_turn_after_next(
    turn: &mut TurnMachineState,
    source: ObjectReference,
    player: PlayerId,
    created_at: crate::state::Timestamp,
) {
    turn.schedule_mut().turns_after_next.push(TurnGrant {
        player,
        source: Some(source),
        created_at,
    });
}

/// Adds an effect of control of a player to the schedule. It overwrites an
/// effect that waits for the same span of the same player (CR 723.1a).
pub(super) fn push_player_control(
    turn: &mut TurnMachineState,
    controller: PlayerId,
    player: PlayerId,
    span: crate::state::ControlSpan,
    source: ObjectReference,
) {
    let controls = &mut turn.schedule_mut().controls;
    controls.retain(|held| held.active || held.controlled != player || held.span != span);
    controls.push(crate::state::PlayerControl {
        controller,
        controlled: player,
        span,
        source,
        active: false,
    });
}

type EmptyStackBoundary = fn(&mut MagicEngine, MagicCommandMeta) -> MagicOutcome;

#[path = "turn_phases.rs"]
pub(super) mod phases;

#[cfg(test)]
#[path = "turn_designation_tests.rs"]
mod designation_tests;

/// What the turn does when every player passes on an empty stack in each part
/// (CR 500.2), keyed by the part. The untap step and cleanup never reach this
/// boundary: the untap step grants no priority and cleanup has its own owner.
const EMPTY_STACK_BOUNDARIES: &[(MagicTurnPart, EmptyStackBoundary)] = &[
    (
        MagicTurnPart::new(PhaseKind::Beginning, Some(StepKind::Upkeep)),
        MagicEngine::leave_upkeep,
    ),
    (
        MagicTurnPart::new(PhaseKind::Beginning, Some(StepKind::Draw)),
        MagicEngine::enter_precombat_main,
    ),
    (
        MagicTurnPart::new(PhaseKind::PrecombatMain, None),
        MagicEngine::begin_combat,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
        MagicEngine::open_attack_declaration,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::DeclareAttackers)),
        MagicEngine::after_attack_declaration,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::DeclareBlockers)),
        MagicEngine::after_block_declaration,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::FirstStrikeCombatDamage)),
        MagicEngine::regular_combat_damage,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::CombatDamage)),
        MagicEngine::end_combat_damage,
    ),
    (
        MagicTurnPart::new(PhaseKind::Combat, Some(StepKind::EndOfCombat)),
        MagicEngine::enter_postcombat_main,
    ),
    (
        MagicTurnPart::new(PhaseKind::PostcombatMain, None),
        MagicEngine::enter_end_step,
    ),
    (
        MagicTurnPart::new(PhaseKind::Ending, Some(StepKind::Cleanup)),
        MagicEngine::advance_turn,
    ),
    (
        MagicTurnPart::new(PhaseKind::Ending, Some(StepKind::End)),
        MagicEngine::leave_end_step,
    ),
];

/// The rule of the commits that end a turn and begin the next one.
pub(in crate::game) const TURN_ADVANCE: RuleTag = RuleTag(25);

impl MagicEngine {
    pub(super) fn advance_empty_stack(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let turn = &self.active_flow().turn;
        let part = MagicTurnPart::new(turn.phase, turn.step);
        match EMPTY_STACK_BOUNDARIES.iter().find(|(at, _)| *at == part) {
            Some((_, boundary)) => boundary(self, meta),
            None => faulted(EngineFault::UnsupportedTurnBoundary),
        }
    }

    fn after_attack_declaration(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let combat = self.active_flow().combat.as_ref();
        match combat.map(|value| (value.stage, value.had_attackers)) {
            None if self.active_player().is_none() => self.end_combat_damage(meta),
            Some((CombatStage::AttackersDeclared, false)) => self.end_combat_damage(meta),
            Some((CombatStage::AttackersDeclared, true)) => self.open_block_declaration(meta),
            _ => faulted(EngineFault::CombatStage),
        }
    }

    fn after_block_declaration(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let stage = self.active_flow().combat.as_ref().map(|value| value.stage);
        match stage {
            Some(CombatStage::BlockersDeclared) => self.combat_damage(meta),
            _ => faulted(EngineFault::CombatStage),
        }
    }

    fn leave_upkeep(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        // A phase that holds only its upkeep step has no draw step, and
        // takes no pending skip of one (rules 500.10 and 614.10a).
        if self.active_flow().turn.phase_upkeep_only() {
            self.enter_precombat_main(meta)
        } else if self.active_flow().turn.ordinal == 1 && self.active_game().player_ring.len() == 2
        {
            // Only the first draw step of the game is skipped (rule 103.8a).
            self.enter_precombat_main(meta)
        } else if self.active_player().is_some_and(|player| {
            phases::has_skip(
                &self.active_flow().turn,
                player,
                vizier_rules::TurnSkipPart::DrawStep,
            )
        }) {
            // A one-time skip is used before a continuous one (CR 616.1).
            self.leave_phase(meta, PhaseKind::PrecombatMain, true)
        } else if !self.pack.has_draw_replacement() && self.state.effects().is_empty() {
            self.begin_draw_step(meta)
        } else {
            match self
                .active_player()
                .map(|player| super::skip_replacement::mandatory_draw_skip(self, player))
            {
                Some(Ok(true)) => self.enter_precombat_main(meta),
                Some(Ok(false)) | None => self.begin_draw_step(meta),
                Some(Err(error)) => faulted(error),
            }
        }
    }

    /// The player chose to skip the draw step. The life of that choice is
    /// gained as the turn goes on to the main phase.
    fn skip_draw_step(
        &mut self,
        meta: MagicCommandMeta,
        (player, life): (PlayerId, i64),
    ) -> MagicOutcome {
        let gained = super::effect_creation::life_change_mutation(self.rules_query(), player, life);
        // The answer is used: no draw of this step waits for it.
        super::skip_replacement::clear_completed_draw_cursor(self);
        match gained {
            Ok(gained) => self.leave_phase_with(
                meta,
                PhaseKind::PrecombatMain,
                false,
                gained.into_iter().collect(),
            ),
            Err(error) => faulted(error),
        }
    }

    fn begin_draw_step(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        if let Some(outcome) = self.try_commit_settled_draw_step(meta) {
            return outcome;
        }
        self.begin_draw_step_slow(meta)
    }

    #[cold]
    #[inline(never)]
    fn begin_draw_step_slow(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        if let Some(skipped) = super::skip_replacement::skipped_draw_step(self) {
            return self.skip_draw_step(meta, skipped);
        }
        let active = self.priority_starter();
        let before_turn = self.active_flow().turn.clone();
        let after_turn = match with_part(&before_turn, PhaseKind::Beginning, Some(StepKind::Draw)) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let mut mutations = Vec::new();
        if let Some(player) = self.active_player() {
            mutations.extend(self.clear_upkeep_combat_history(player));
        }
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        if let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations) {
            return faulted(error);
        }
        let plan = BoundaryPlan {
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
            draws: self
                .active_player()
                .map(|player| DrawInstruction {
                    player,
                    count: 1,
                    observation: None,
                })
                .into_iter()
                .collect(),
            random_discards: Vec::new(),
            zone_change_batches: Vec::new(),
            post_zone_change_library_edits: Vec::new(),
            after: Vec::new(),
            mana_activations: Vec::new(),
        };
        // The draw of the turn asks for a miracle card and for a permanent
        // that offers to reveal the card.
        if (self.pack.has_miracle() || self.pack.reveals_first_draws())
            && let Some(outcome) = super::miracle::draw::begin_turn(self, meta, plan.clone())
        {
            return outcome;
        }
        self.commit_with_state_based_plan(meta, RulesSource::Rule(RuleTag(12)), plan, active)
    }

    fn clear_upkeep_combat_history(&self, player: PlayerId) -> Vec<MagicEventKind> {
        let objects = self
            .state
            .objects_with_designations_in(self.state.active_game_id());
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_upkeep_history_query(objects.len());
        let mutations = objects
            .into_iter()
            .filter_map(|object| {
                let state = self.state.active_object(object)?;
                let after = vizier_engine::designation_expiration::expired_designations(
                    &state.designations,
                    |designation| {
                        designation.kind == BLOCKED_SINCE_UPKEEP_DESIGNATION
                            && designation.value == TypedValue::Player(player)
                    },
                )?;
                Some(MagicEventKind::ObjectDesignationsChanged {
                    object,
                    before: state.designations.clone(),
                    after: after.into(),
                })
            })
            .collect::<Vec<_>>();
        if self.execution_mode == crate::ExecutionMode::Checked || crate::state::verifying_memos() {
            assert_eq!(
                mutations,
                self.clear_upkeep_combat_history_reference(player),
                "indexed upkeep history must match the complete scan"
            );
        }
        mutations
    }

    // Preserve the original complete scan independently of candidate selection
    // and the allocation-saving designation helper above.
    fn clear_upkeep_combat_history_reference(&self, player: PlayerId) -> Vec<MagicEventKind> {
        self.state
            .active_objects()
            .filter_map(|(object, state)| {
                #[cfg(any(test, feature = "runtime-profiling"))]
                crate::state::profile::record_upkeep_history_reference_object();
                let before = state.designations.clone();
                let mut after = before.clone();
                after.retain(|designation| {
                    designation.kind != BLOCKED_SINCE_UPKEEP_DESIGNATION
                        || designation.value != TypedValue::Player(player)
                });
                (after != before).then_some(MagicEventKind::ObjectDesignationsChanged {
                    object,
                    before,
                    after,
                })
            })
            .collect()
    }

    fn open_attack_declaration(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let before_turn = self.active_flow().turn.clone();
        let after_turn = match with_part(
            &before_turn,
            PhaseKind::Combat,
            Some(StepKind::DeclareAttackers),
        ) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let settled = self.settled_isolated_phase_ready();
        let mut mutations = Vec::new();
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        if !settled && let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations)
        {
            return faulted(error);
        }
        if self.active_player().is_none() {
            if let Some(combat) = &self.active_flow().combat {
                mutations.push(MagicEventKind::CombatChanged {
                    game: self.state.active_game_id(),
                    flow: self.active_flow_id(),
                    before: Some(combat.clone()),
                    after: None,
                });
            }
            mutations.push(self.priority_after_passes(self.priority_starter()));
        } else {
            mutations.push(MagicEventKind::PriorityChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: self.active_flow().priority.clone(),
                after: PriorityState::Unavailable,
            });
        }
        if settled {
            return self.commit_settled_isolated_events(
                meta,
                &RulesSource::Rule(RuleTag(21)),
                mutations,
            );
        }
        self.commit(meta, RulesSource::Rule(RuleTag(21)), mutations)
    }

    fn open_block_declaration(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        if let Some(effect) = super::random_block_assignment::active(self) {
            return super::random_block_assignment::begin(self, meta, effect);
        }
        let before_turn = self.active_flow().turn.clone();
        let after_turn = match with_part(
            &before_turn,
            PhaseKind::Combat,
            Some(StepKind::DeclareBlockers),
        ) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let settled = self.settled_isolated_phase_ready();
        let mut mutations = Vec::new();
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        if !settled && let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations)
        {
            return faulted(error);
        }
        mutations.push(MagicEventKind::PriorityChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: self.active_flow().priority.clone(),
            after: PriorityState::Unavailable,
        });
        let source = RulesSource::Rule(RuleTag(22));
        let combat = self.active_flow().combat.as_ref();
        if combat.is_some_and(|combat| !self.blocks_awaited(combat, None)) {
            return self.end_block_declaration(meta, source, mutations);
        }
        if settled {
            return self.commit_settled_isolated_events(meta, &source, mutations);
        }
        self.commit(meta, source, mutations)
    }

    fn cleanup_combat_effects(
        &self,
        transition: &BoundaryTransition,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        self.append_duration_expirations(&self.state, transition, mutations);
    }

    fn priority_after_passes(&self, holder: PlayerId) -> MagicEventKind {
        MagicEventKind::PriorityChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: self.active_flow().priority.clone(),
            after: priority_window(holder, self.state.revision.0 + 1),
        }
    }

    fn advance_turn(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        super::hand_size::begin_turn(self, meta)
    }

    pub(super) fn finish_turn_replacements(
        &mut self,
        meta: MagicCommandMeta,
        skipped_sources: &[ObjectId],
        advance: super::turn_preparation::PreparedTurnAdvance,
    ) -> MagicOutcome {
        let meta = self.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
        let cleanup = super::skip_replacement::TurnAnswers::of(self.in_flight.as_ref())
            .cleanup
            .to_vec();
        if let Some(outcome) = super::turn_cleanup::begin(self, meta, &cleanup) {
            return outcome;
        }
        let plan = match self.untap_step_plan_after_advance(skipped_sources, advance) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        self.run_untap_step(meta, plan)
    }

    pub(super) fn run_untap_step(
        &mut self,
        meta: MagicCommandMeta,
        plan: UntapStepPlan,
    ) -> MagicOutcome {
        let progress = match self.untap_selection_progress(&plan, Vec::new()) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        match progress {
            UntapSelectionProgress::Complete(chosen) => {
                self.finish_untap_selection(meta, plan, chosen)
            }
            UntapSelectionProgress::Choice(choice) => {
                self.suspend_untap_choice(meta, plan.next, choice)
            }
        }
    }

    pub(super) fn untap_step_plan(&self) -> Result<UntapStepPlan, EngineFault> {
        self.untap_step_plan_for(self.in_flight.as_ref())
    }

    /// The untap step `cursor`'s answers lead to, whether or not the cursor
    /// is installed. A resume takes its cursor out before answering it.
    pub(super) fn untap_step_plan_for(
        &self,
        cursor: Option<&super::in_flight::InFlightAction>,
    ) -> Result<UntapStepPlan, EngineFault> {
        if self.added_beginning_pending() {
            return self.added_untap_plan();
        }
        let answers = super::skip_replacement::TurnAnswers::of(cursor);
        let (sources, advance) = super::skip_replacement::completed_turn_advance(self, answers)?;
        self.untap_step_plan_after_advance(&sources, advance)
    }

    fn untap_step_plan_after_advance(
        &self,
        skipped_sources: &[ObjectId],
        mut advance: super::turn_preparation::PreparedTurnAdvance,
    ) -> Result<UntapStepPlan, EngineFault> {
        let before_turn = self.active_flow().turn.clone();
        let prospective = self.prospective_turn(skipped_sources.len())?;
        let next = prospective.player;
        let mut pending_skips = prospective.pending_skips;
        let step_removed = phases::take_skip(
            &mut pending_skips,
            next,
            vizier_rules::TurnSkipPart::UntapStep,
        );
        let (skip_untap, restrictions) =
            self.prepare_untap_advance(&mut advance, next, step_removed)?;
        let query = super::turn_queries::UntapQuery::new(self, advance.query_state.as_deref());
        // Granted turns are taken from the front, after the skipped ones.
        let granted = before_turn
            .schedule()
            .filter(|_| prospective.extra_turn)
            .and_then(|schedule| {
                let taken = schedule
                    .upcoming_turns
                    .len()
                    .checked_sub(prospective.upcoming_turns.len() + 1)?;
                schedule.upcoming_turns.get(taken).cloned()
            });
        let upcoming_turns = prospective.upcoming_turns;
        let turn_id = before_turn
            .turn
            .0
            .checked_add(1)
            .map(TurnId)
            .ok_or(EngineFault::TurnOverflow)?;
        let cleanup_turn = with_part(&before_turn, PhaseKind::Ending, Some(StepKind::Cleanup))?;
        let mut untap_turn = with_part(&cleanup_turn, PhaseKind::Beginning, Some(StepKind::Untap))?;
        untap_turn.turn = turn_id;
        untap_turn.ordinal = before_turn
            .ordinal
            .checked_add(1)
            .ok_or(EngineFault::TurnOverflow)?;
        untap_turn.started_at = self.state.next_timestamp;
        std::sync::Arc::make_mut(&mut untap_turn.player_turn_starts)
            .insert(next, untap_turn.started_at);
        untap_turn.player = crate::state::TurnPlayer::Active(next);
        untap_turn.normal_turn_player = prospective.normal_turn_player;
        untap_turn.cleanup_iteration = 0;
        if upcoming_turns.is_empty() && pending_skips.is_empty() {
            if let Some(schedule) = untap_turn.schedule.as_deref_mut() {
                schedule.upcoming_turns.clear();
                schedule.pending_skips.clear();
            }
        } else {
            let schedule = untap_turn.schedule_mut();
            schedule.upcoming_turns = upcoming_turns;
            schedule.pending_skips = pending_skips;
        }
        phases::begin_turn(&mut untap_turn, next);
        untap_turn.normalize_schedule();
        let mut upkeep_turn = with_part(&untap_turn, PhaseKind::Beginning, Some(StepKind::Upkeep))?;
        upkeep_turn.record_upkeep_start(self.state.next_timestamp);
        let limits = if skip_untap {
            Vec::new()
        } else {
            self.untap_limits(&restrictions, next)
        };
        let optional_sources = if skip_untap {
            Vec::new()
        } else {
            query.optional_untap_sources(next, &restrictions)?
        };
        Ok(UntapStepPlan {
            cleanup_turn,
            untap_turn,
            upkeep_turn,
            restrictions,
            next,
            granted,
            turn_id,
            skip_untap,
            limits,
            optional_sources,
            added: false,
            advance,
        })
    }

    /// Whether a live rule skips each extra turn that `player` would begin.
    fn skips_extra_turns(&self, player: PlayerId) -> Result<bool, EngineFault> {
        let query = super::turn_queries::UntapQuery::new(self, None).rules;
        Ok(query.live_static_restrictions()?.iter().any(|restriction| {
            let vizier_content_magic::StaticRestriction::SkipExtraTurns { subject } =
                restriction.restriction
            else {
                return false;
            };
            match subject {
                vizier_content_magic::StaticPlayerReference::EachPlayer => true,
                vizier_content_magic::StaticPlayerReference::Opponents => query
                    .controller(restriction.source)
                    .is_some_and(|controller| query.players_are_opponents(controller, player)),
                vizier_content_magic::StaticPlayerReference::SourceController
                | vizier_content_magic::StaticPlayerReference::ChosenPlayer => false,
            }
        }))
    }

    pub(super) fn prospective_turn(&self, skipped: usize) -> Result<ProspectiveTurn, EngineFault> {
        let before = &self.active_flow().turn;
        let mut upcoming_turns = before
            .schedule()
            .map(|schedule| schedule.upcoming_turns.clone())
            .unwrap_or_default();
        let mut normal_cursor = before.normal_turn_player;
        let ring = &self.active_game().player_ring;
        let mut normal_index = ring
            .iter()
            .position(|player| *player == normal_cursor)
            .ok_or(EngineFault::UnsupportedTurnBoundary)?;
        let mut departed_turns = std::collections::BTreeSet::new();
        let mut pending_skips = before
            .schedule()
            .map(|schedule| schedule.pending_skips.clone())
            .unwrap_or_default();
        let turn_skips = pending_skips
            .iter()
            .filter(|(skip, _)| skip.part == vizier_rules::TurnSkipPart::Turn)
            .try_fold(0_usize, |total, (_, count)| {
                total.checked_add(usize::from(*count))
            })
            .ok_or(EngineFault::TurnOverflow)?;
        for occurrence in 0..=skipped {
            // A departed player's granted and normal turns never begin. Keep
            // their would-begin positions for duration expiration (CR 800.4m).
            let mut eligible = None;
            // Each pending skip can pass over one more round of the ring.
            let candidates = turn_skips
                .checked_add(1)
                .and_then(|rounds| ring.len().checked_mul(rounds))
                .and_then(|normal| normal.checked_add(upcoming_turns.len()))
                .ok_or(EngineFault::TurnOverflow)?;
            for _ in 0..candidates {
                let candidate = if let Some(grant) = upcoming_turns.pop_front() {
                    (grant.player, true, grant.source)
                } else {
                    normal_index = (normal_index + 1) % ring.len();
                    normal_cursor = ring[normal_index];
                    (normal_cursor, false, None)
                };
                if crate::state::player_is_playing(
                    &self.state,
                    self.state.active_game_id(),
                    candidate.0,
                ) {
                    // A skipped turn never begins, so it expires nothing
                    // that waits for the player's next turn (CR 614.10a).
                    // A pending skip is used before the rule that skips
                    // every extra turn: the player chooses that order.
                    if phases::take_skip(
                        &mut pending_skips,
                        candidate.0,
                        vizier_rules::TurnSkipPart::Turn,
                    ) || candidate.1 && self.skips_extra_turns(candidate.0)?
                    {
                        continue;
                    }
                    eligible = Some(candidate);
                    break;
                }
                departed_turns.insert(candidate.0);
            }
            let (player, extra_turn, source) =
                eligible.ok_or(EngineFault::UnsupportedTurnBoundary)?;
            if occurrence == skipped {
                return Ok(ProspectiveTurn {
                    player,
                    normal_turn_player: normal_cursor,
                    extra_turn,
                    occurrence: u32::try_from(occurrence).map_err(|_| EngineFault::TurnOverflow)?,
                    source,
                    upcoming_turns,
                    departed_turns,
                    pending_skips,
                });
            }
        }
        unreachable!("inclusive prospective-turn loop")
    }

    fn finish_untap_selection(
        &mut self,
        meta: MagicCommandMeta,
        plan: UntapStepPlan,
        constrained_choices: Vec<ObjectId>,
    ) -> MagicOutcome {
        let Some((&target, remaining)) = plan.optional_sources.split_first() else {
            return self.commit_untap_step(meta, plan, &constrained_choices, &[]);
        };
        self.suspend_optional_untap_choice(
            meta,
            plan.next,
            target,
            super::in_flight::OptionalUntapProgress {
                constrained_choices,
                remaining: remaining.to_vec(),
                kept_tapped: Vec::new(),
            },
        )
    }

    pub(super) fn commit_untap_step(
        &mut self,
        meta: MagicCommandMeta,
        plan: UntapStepPlan,
        chosen: &[ObjectId],
        kept_tapped: &[ObjectId],
    ) -> MagicOutcome {
        let after_turn_start_offset = plan.advance.event_count;
        let mut after_turn_start = Vec::new();
        if plan.skip_untap {
            let transition = BoundaryTransition::between(&plan.cleanup_turn, &plan.upkeep_turn);
            let leaves_combat = plan.cleanup_turn.phase == PhaseKind::Combat;
            after_turn_start.push(MagicEventKind::TurnChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: plan.cleanup_turn,
                after: plan.upkeep_turn,
            });
            // Mana that lasts until end of turn is lost as the turn ends.
            after_turn_start.extend(self.expired_mana(
                plan.advance.query_state.as_deref().unwrap_or(&self.state),
                &transition,
            ));
            if leaves_combat {
                self.leave_combat(&transition, &mut after_turn_start);
            }
            self.append_duration_expirations(
                plan.advance.query_state.as_deref().unwrap_or(&self.state),
                &transition,
                &mut after_turn_start,
            );
            if let Err(error) = self.append_scheduled_boundary_after(
                &transition,
                &mut after_turn_start,
                after_turn_start_offset,
            ) {
                return faulted(error);
            }
            if !plan.added {
                after_turn_start.extend(super::schedule::turn_gate::open(
                    self.rules_query(),
                    plan.turn_id,
                    plan.next,
                    plan.granted.as_ref(),
                ));
                self.reset_turn_facts(plan.turn_id, &mut after_turn_start);
            }
        } else {
            let leaves_combat = plan.cleanup_turn.phase == PhaseKind::Combat;
            let transition = BoundaryTransition::between(&plan.cleanup_turn, &plan.untap_turn);
            after_turn_start.push(MagicEventKind::TurnChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: plan.cleanup_turn,
                after: plan.untap_turn.clone(),
            });
            after_turn_start.extend(self.expired_mana(
                plan.advance.query_state.as_deref().unwrap_or(&self.state),
                &transition,
            ));
            if leaves_combat {
                self.leave_combat(&transition, &mut after_turn_start);
            }
            self.append_duration_expirations(
                plan.advance.query_state.as_deref().unwrap_or(&self.state),
                &transition,
                &mut after_turn_start,
            );
            if let Err(error) = self.append_scheduled_boundary_after(
                &transition,
                &mut after_turn_start,
                after_turn_start_offset,
            ) {
                return faulted(error);
            }
            if !plan.added {
                after_turn_start.extend(super::schedule::turn_gate::open(
                    self.rules_query(),
                    plan.turn_id,
                    plan.next,
                    plan.granted.as_ref(),
                ));
            }
            if let Err(code) =
                super::turn_queries::UntapQuery::new(self, plan.advance.query_state.as_deref())
                    .untap_active_permanents(
                        plan.next,
                        &plan.restrictions,
                        &plan.limits,
                        chosen,
                        kept_tapped,
                        &mut after_turn_start,
                    )
            {
                return faulted(code);
            }
            if !plan.added {
                self.reset_turn_facts(plan.turn_id, &mut after_turn_start);
            }
            let transition = BoundaryTransition::between(&plan.untap_turn, &plan.upkeep_turn);
            // One-shot untap restrictions survive untap and expire at upkeep.
            self.append_duration_expirations(
                plan.advance.query_state.as_deref().unwrap_or(&self.state),
                &transition,
                &mut after_turn_start,
            );
            after_turn_start.push(MagicEventKind::TurnChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: plan.untap_turn,
                after: plan.upkeep_turn,
            });
            if let Err(error) = self.append_scheduled_boundary_after(
                &transition,
                &mut after_turn_start,
                after_turn_start_offset,
            ) {
                return faulted(error);
            }
        }
        let suspended = self.in_flight.take();
        let outcome = self.commit_turn_start_with_state_based(
            meta,
            RulesSource::Rule(TURN_ADVANCE),
            super::command::TurnStartPlan {
                before: plan.advance.before,
                cleanup: plan.advance.cleanup,
                after_cleanup: plan.advance.between,
                untap_expirations: plan.advance.untap_expirations,
                phasing: plan.advance.phasing,
                after: after_turn_start,
                turn_starts: !plan.added,
            },
            plan.next,
        );
        // A committed upkeep can open a modal trigger or another decision.
        // Preserve that new cursor; only a failed turn start restores the old one.
        if matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ) {
            self.in_flight = suspended;
        }
        outcome
    }

    pub(in crate::game) fn reset_turn_facts(
        &self,
        turn: TurnId,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        for player in self.active_game().players.values() {
            let before = player.turn_usage.clone();
            let mut after = before.clone();
            after.previous_turn_spells_cast = before.spells_cast;
            after.reset(turn);
            mutations.push(MagicEventKind::TurnUsageChanged {
                game: self.state.active_game_id(),
                player: player.id,
                before,
                after,
            });
        }
    }

    pub(super) fn push_turn_transition(
        &self,
        mutations: &mut Vec<MagicEventKind>,
        before: TurnMachineState,
        after: TurnMachineState,
    ) -> BoundaryTransition {
        let mut after = after;
        if after.step == Some(StepKind::Upkeep) && after.step_ordinal != before.step_ordinal {
            after.record_upkeep_start(self.state.next_timestamp);
        }
        let transition = BoundaryTransition::between(&before, &after);
        self.clear_first_draws(&before, &after, mutations);
        let expiration = self.expired_mana(&self.state, &transition);
        mutations.push(MagicEventKind::TurnChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before,
            after,
        });
        mutations.extend(expiration);
        transition
    }

    /// The pools of `state` that empty as `transition` ends a step, a phase or
    /// the turn (rules 106.4 and 500.5).
    fn expired_mana(
        &self,
        state: &crate::state::MagicState,
        transition: &BoundaryTransition,
    ) -> Vec<MagicEventKind> {
        let rules = std::cell::OnceCell::new();
        mana_expiration_mutations(state, transition, |player, pool| {
            let rules = rules.get_or_init(|| self.live_static_restrictions().unwrap_or_default());
            self.pool_after_emptying(player, pool, rules, |unit| {
                transition.expires_mana(unit.expires)
            })
        })
    }

    /// A second draw step of one turn has its own first draw. A new turn
    /// clears the fact with the other turn usage.
    fn clear_first_draws(
        &self,
        before: &TurnMachineState,
        after: &TurnMachineState,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        if after.step != Some(StepKind::Draw)
            || after.step_ordinal == before.step_ordinal
            || after.turn != before.turn
        {
            return;
        }
        for player in self.active_game().players.values() {
            if !player.turn_usage.drew_in_draw_step {
                continue;
            }
            let mut usage = player.turn_usage.clone();
            usage.drew_in_draw_step = false;
            mutations.push(MagicEventKind::TurnUsageChanged {
                game: self.state.active_game_id(),
                player: player.id,
                before: player.turn_usage.clone(),
                after: usage,
            });
        }
    }

    pub(in crate::game) fn append_scheduled_boundary(
        &self,
        transition: &BoundaryTransition,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        self.append_scheduled_boundary_after(transition, mutations, 0)
    }

    fn append_scheduled_boundary_after(
        &self,
        transition: &BoundaryTransition,
        mutations: &mut Vec<MagicEventKind>,
        prior_event_count: usize,
    ) -> Result<(), EngineFault> {
        if self.state.effects().is_empty() {
            return Ok(());
        }
        let index = mutations
            .iter()
            .rposition(|mutation| {
                matches!(
                    mutation,
                    MagicEventKind::TurnChanged {
                        game,
                        flow,
                        before,
                        after,
                    } if *game == self.state.active_game_id()
                        && *flow == self.active_flow_id()
                        && BoundaryTransition::between(before, after) == *transition
                )
            })
            .ok_or(EngineFault::UnsupportedTurnBoundary)?;
        let event_offset = prior_event_count
            .checked_add(index)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let caused_by = u64::try_from(event_offset)
            .ok()
            .and_then(|offset| self.state.next_event.0.checked_add(offset))
            .map(vizier_core::EventSeq)
            .ok_or(EngineFault::ProgramEvaluation)?;
        mutations.extend(super::schedule::boundary_mutations(
            &self.state,
            &self.pack,
            &self.characteristic_rules,
            transition,
            caused_by,
        )?);
        Ok(())
    }

    /// Whether a rule keeps the damage on `object` through the cleanup step
    /// (rule 514.2). Only a damaged permanent is asked.
    pub(super) fn keeps_damage(&self, object: ObjectId) -> bool {
        self.static_restrictions(object)
            .is_some_and(|restrictions| {
                restrictions.iter().any(|restriction| {
                    matches!(
                        restriction,
                        vizier_content_magic::StaticRestriction::Prohibition {
                            act: vizier_rules::ProhibitedAct::DamageRemoval,
                            ..
                        }
                    )
                })
            })
    }

    pub(super) fn cleanup_turn_facts(
        &self,
        transition: &BoundaryTransition,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        for object in self.objects_in(self.location(ZoneKind::Battlefield, None)) {
            let Some(ObjectRole::Permanent(before)) = self
                .state
                .objects()
                .get(*object)
                .map(|value| value.role.clone())
            else {
                continue;
            };
            if before.damage.marked != CheckedI64::ZERO && !self.keeps_damage(*object) {
                let mut after = before.damage.clone();
                after.marked = CheckedI64::ZERO;
                after.deathtouch_sources.clear();
                after.last_marked_at = None;
                mutations.push(MagicEventKind::DamageChanged {
                    object: *object,
                    before: before.damage,
                    after,
                });
            }
        }
        self.append_duration_expirations(&self.state, transition, mutations);
    }

    /// The effects that end at `transition`, and the copy layers they held.
    /// `base` is the state that `events` apply to.
    pub(in crate::game) fn append_duration_expirations(
        &self,
        base: &crate::state::MagicState,
        transition: &BoundaryTransition,
        events: &mut Vec<MagicEventKind>,
    ) {
        let first = events.len();
        events.extend(self.duration_expiration_mutations(transition));
        if events.len() > first && !base.effects().is_empty() {
            super::copy_effect::end_layers(base, events, first);
        }
    }

    fn duration_expiration_mutations(
        &self,
        transition: &BoundaryTransition,
    ) -> Vec<MagicEventKind> {
        let mut mutations = if self.state.effects().is_empty() {
            Vec::new()
        } else {
            self.state
                .active_effects()
                .filter(|(_, value)| {
                    transition.expires_duration(
                        &value.duration,
                        self.state.active_game_id(),
                        self.active_flow_id(),
                    )
                })
                .map(|(effect, value)| MagicEventKind::EffectRemoved {
                    effect,
                    before: Box::new(value.clone()),
                })
                .collect::<Vec<_>>()
        };
        if crate::state::verifying_memos()
            || self.state.has_objects_with_designations()
            || self
                .state
                .active_instance()
                .players
                .values()
                .any(|player| !player.designations.is_empty())
        {
            super::designation_expiration::append(self, transition, &mut mutations);
        }
        mutations
    }

    fn suspend_untap_choice(
        &mut self,
        meta: MagicCommandMeta,
        player: PlayerId,
        choice: UntapChoice,
    ) -> MagicOutcome {
        let in_flight = match self.in_flight.take() {
            Some(mut value) => {
                if let Err(error) = value.continue_untap_object_choice(
                    player,
                    choice.limit.source,
                    choice.candidates.clone(),
                    choice.chosen,
                ) {
                    self.in_flight = Some(value);
                    return faulted(error);
                }
                value
            }
            None => match super::in_flight::InFlightAction::for_untap_object_choice(
                &self.state,
                meta,
                choice.limit.source,
                player,
                choice.candidates.clone(),
                choice.chosen,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            },
        };
        let pending = PendingObjectChoiceDecision {
            id: in_flight.decision,
            player,
            authority: self.untap_authority(player),
            source: choice.limit.source,
            expected_revision: in_flight.decision_revision,
            candidates: choice.candidates,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::SuspendedObjectChoice(pending)
    }

    pub(super) fn valid_untap_choice_subject(
        &self,
        source: ObjectId,
        in_flight: &super::in_flight::InFlightAction,
    ) -> bool {
        use super::in_flight::InFlightStage;
        match &in_flight.stage {
            InFlightStage::TapStateChoice {
                target,
                optional_untap: Some(_),
            } => *target == source,
            InFlightStage::ObjectChoice { candidates, chosen } => {
                let Ok(plan) = self.untap_step_plan() else {
                    return false;
                };
                matches!(self.untap_selection_progress(&plan, chosen.clone()),
                    Ok(UntapSelectionProgress::Choice(choice))
                    if plan.next == in_flight.decision_player
                        && untap_limit_source_matches(&plan, choice.limit, source)
                        && choice.chosen == *chosen
                        && super::object_choice::same_candidate_set(&choice.candidates, candidates))
            }
            _ => false,
        }
    }

    pub(super) fn current_untap_choice_candidates(
        &self,
        source: ObjectId,
        chosen: &[ObjectId],
    ) -> Option<Vec<ObjectId>> {
        let plan = self.untap_step_plan().ok()?;
        let UntapSelectionProgress::Choice(choice) =
            self.untap_selection_progress(&plan, chosen.to_vec()).ok()?
        else {
            return None;
        };
        (untap_limit_source_matches(&plan, choice.limit, source) && choice.chosen == chosen)
            .then_some(choice.candidates)
    }

    pub(super) fn current_untap_choice_type(
        &self,
        source: ObjectId,
        chosen: &[ObjectId],
    ) -> Option<UntapLimited> {
        let plan = self.untap_step_plan().ok()?;
        let UntapSelectionProgress::Choice(choice) =
            self.untap_selection_progress(&plan, chosen.to_vec()).ok()?
        else {
            return None;
        };
        (untap_limit_source_matches(&plan, choice.limit, source) && choice.chosen == chosen)
            .then_some(choice.limit.permanents)
    }

    pub(super) fn finish_suspended_untap(
        &mut self,
        meta: MagicCommandMeta,
        source: ObjectId,
        chosen: &[ObjectId],
        selected: ObjectId,
        in_flight: &mut super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        let plan = match self.untap_step_plan_for(Some(in_flight)) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let progress = match self.untap_selection_progress(&plan, chosen.to_vec()) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let UntapSelectionProgress::Choice(choice) = progress else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        if !untap_limit_source_matches(&plan, choice.limit, source)
            || choice.chosen != chosen
            || !choice.candidates.contains(&selected)
        {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let mut chosen = choice.chosen;
        chosen.push(selected);
        let progress = match self.untap_selection_progress(&plan, chosen) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        match progress {
            UntapSelectionProgress::Complete(chosen) => {
                self.in_flight = Some(in_flight.clone());
                self.finish_untap_selection(meta, plan, chosen)
            }
            UntapSelectionProgress::Choice(choice) => {
                if let Err(code) = in_flight.continue_untap_object_choice(
                    plan.next,
                    choice.limit.source,
                    choice.candidates.clone(),
                    choice.chosen,
                ) {
                    return faulted(code);
                }
                MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
                    id: in_flight.decision,
                    player: plan.next,
                    authority: self.untap_authority(plan.next),
                    source: choice.limit.source,
                    expected_revision: in_flight.decision_revision,
                    candidates: choice.candidates,
                })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LiveStaticRestriction {
    /// The creating effect, when a resolution supplies this restriction.
    pub(super) effect: Option<crate::state::EffectId>,
    pub(super) source: ObjectId,
    /// The player whom a resolution fixed as "you". A rule of a permanent
    /// has none: it names the players relative to its source.
    pub(super) fixed_player: Option<PlayerId>,
    pub(super) program: vizier_content_magic::ProgramId,
    pub(super) timestamp: crate::state::Timestamp,
    pub(super) restriction: StaticRestriction,
}

/// Shared slice of live static restrictions; empty requires no allocation or
/// atomic reference count update.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::game) struct LiveStaticRestrictions(Option<std::sync::Arc<[LiveStaticRestriction]>>);

impl LiveStaticRestrictions {
    pub(in crate::game) const EMPTY: Self = Self(None);

    pub(in crate::game) fn from_vec(values: Vec<LiveStaticRestriction>) -> Self {
        if values.is_empty() {
            Self::EMPTY
        } else {
            Self(Some(values.into()))
        }
    }
}

impl std::ops::Deref for LiveStaticRestrictions {
    type Target = [LiveStaticRestriction];

    fn deref(&self) -> &Self::Target {
        self.0.as_deref().unwrap_or(&[])
    }
}

impl LiveStaticRestriction {
    /// The player whom the rule names "you".
    pub(super) fn you(&self, query: super::query::RulesQuery<'_>) -> Option<PlayerId> {
        self.fixed_player.or_else(|| query.controller(self.source))
    }
}

#[derive(Debug, Clone)]
pub(super) struct ProspectiveTurn {
    pub(super) player: PlayerId,
    normal_turn_player: PlayerId,
    pub(super) extra_turn: bool,
    pub(super) occurrence: u32,
    pub(super) source: Option<ObjectReference>,
    upcoming_turns: std::collections::VecDeque<TurnGrant>,
    pub(super) departed_turns: std::collections::BTreeSet<PlayerId>,
    pending_skips: std::collections::BTreeMap<crate::state::TurnSkip, u16>,
}

#[derive(Debug, Clone)]
pub(super) struct UntapStepPlan {
    cleanup_turn: TurnMachineState,
    untap_turn: TurnMachineState,
    upkeep_turn: TurnMachineState,
    pub(super) restrictions: LiveStaticRestrictions,
    pub(super) next: PlayerId,
    /// The grant of the extra turn that begins, if it is one.
    granted: Option<TurnGrant>,
    turn_id: TurnId,
    pub(super) skip_untap: bool,
    pub(super) limits: Vec<UntapMaximum>,
    pub(super) optional_sources: Vec<ObjectId>,
    /// The untap step of a beginning phase that was added to the turn: no
    /// turn starts with it (rule 500.8).
    added: bool,
    advance: super::turn_preparation::PreparedTurnAdvance,
}

impl UntapStepPlan {
    pub(super) fn query<'a>(
        &'a self,
        engine: &'a MagicEngine,
    ) -> super::turn_queries::UntapQuery<'a> {
        super::turn_queries::UntapQuery::new(engine, self.advance.query_state.as_deref())
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UntapMaximum {
    pub(super) source: ObjectId,
    pub(super) permanents: UntapLimited,
    pub(super) maximum: u16,
}

#[derive(Debug, Clone)]
pub(super) enum UntapSelectionProgress {
    Complete(Vec<ObjectId>),
    Choice(UntapChoice),
}

#[derive(Debug, Clone)]
pub(super) struct UntapChoice {
    pub(super) limit: UntapMaximum,
    pub(super) candidates: Vec<ObjectId>,
    pub(super) chosen: Vec<ObjectId>,
}

/// Equivalent tied restrictions impose the same limit. A recipient root may
/// allocate their physical IDs in another order, so its selected restriction
/// source need not be the cursor's original source.
fn untap_limit_source_matches(plan: &UntapStepPlan, limit: UntapMaximum, source: ObjectId) -> bool {
    source == limit.source
        || plan.restrictions.iter().any(|restriction| {
            restriction.source == source
                && matches!(
                    restriction.restriction,
                    StaticRestriction::UntapMaximum {
                        permanents,
                        maximum,
                        ..
                    } if permanents == limit.permanents && maximum == limit.maximum
                )
        })
}

impl MagicEngine {
    /// One limit for each set of counted permanents: the least of those that
    /// bind the player whose untap step it is.
    fn untap_limits(
        &self,
        restrictions: &[LiveStaticRestriction],
        next: PlayerId,
    ) -> Vec<UntapMaximum> {
        let mut limits = Vec::<UntapMaximum>::new();
        for restriction in restrictions {
            let StaticRestriction::UntapMaximum {
                permanents,
                players,
                maximum,
                ..
            } = restriction.restriction
            else {
                continue;
            };
            let you = || {
                restriction
                    .fixed_player
                    .or_else(|| self.rules_query().controller(restriction.source))
            };
            let binds = match players {
                StaticPlayerReference::EachPlayer => true,
                StaticPlayerReference::SourceController => you() == Some(next),
                StaticPlayerReference::Opponents => you().is_some_and(|controller| {
                    super::query::players_are_opponents(&self.state, controller, next)
                }),
                StaticPlayerReference::ChosenPlayer => false,
            };
            if !binds {
                continue;
            }
            let found = UntapMaximum {
                source: restriction.source,
                permanents,
                maximum,
            };
            match limits
                .iter_mut()
                .find(|limit| limit.permanents == permanents)
            {
                Some(limit) if (found.maximum, found.source) < (limit.maximum, limit.source) => {
                    *limit = found;
                }
                Some(_) => {}
                None => limits.push(found),
            }
        }
        limits.sort_by_key(|limit| (untap_order(limit.permanents), limit.source));
        limits
    }
}

/// A limit on each permanent is chosen first: the player is then free to take
/// any permanents that the narrower limits allow.
const fn untap_order(permanents: UntapLimited) -> (u8, bool) {
    let order = match permanents.permanent_type {
        None => 0,
        Some(PermanentType::Land) => 1,
        Some(PermanentType::Creature) => 2,
        Some(PermanentType::Artifact) => 3,
        Some(PermanentType::Enchantment) => 4,
        Some(PermanentType::Planeswalker) => 5,
    };
    (order, permanents.nonbasic)
}

pub(super) fn opening_complete_mutations(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    first: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let context = state
        .active_flow_context()
        .map_err(|_| EngineFault::DecisionRouting)?;
    let before = context.flow().turn.clone();
    let mut after = with_part(&before, PhaseKind::Beginning, Some(StepKind::Upkeep))?;
    // The setup turn is a placeholder. A departed starting seat does not get
    // a turn; retain ordinal one for the first participating player (800.4k).
    after.player = crate::state::TurnPlayer::Active(first);
    after.started_at = state.next_timestamp;
    after.player_turn_starts = [(first, after.started_at)]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    after.player_upkeep_starts = std::sync::Arc::default();
    after.previous_player_upkeep_starts = std::sync::Arc::default();
    after.record_upkeep_start(state.next_timestamp);
    after.normal_turn_player = first;
    let transition = BoundaryTransition::between(&before, &after);
    let mut events = vec![MagicEventKind::TurnChanged {
        game: state.active_game_id(),
        flow: context.flow().id,
        before,
        after,
    }];
    // No rule is in force for mana before the first turn.
    events.extend(mana_expiration_mutations(state, &transition, |_, pool| {
        pool.iter()
            .filter(|unit| !transition.expires_mana(unit.expires))
            .cloned()
            .collect()
    }));
    events.extend(super::schedule::boundary_mutations(
        state,
        pack,
        rules,
        &transition,
        state.next_event,
    )?);
    Ok(events)
}

fn mana_expiration_mutations(
    state: &crate::state::MagicState,
    transition: &BoundaryTransition,
    after_emptying: impl Fn(PlayerId, &[crate::state::ManaUnit]) -> Vec<crate::state::ManaUnit>,
) -> Vec<MagicEventKind> {
    if !transition.expires_mana(ManaExpiry::Step) {
        return Vec::new();
    }
    state
        .active_instance()
        .players
        .values()
        .filter(|player| {
            player
                .mana
                .iter()
                .any(|unit| transition.expires_mana(unit.expires))
        })
        .filter_map(|player| {
            let after = after_emptying(player.id, &player.mana);
            (after != player.mana).then(|| MagicEventKind::ManaChanged {
                game: state.active_game_id(),
                player: player.id,
                before: player.mana.clone(),
                after,
            })
        })
        .collect()
}

pub(super) fn in_opening_setup(state: &crate::state::MagicState) -> bool {
    let context = state.active_flow_context().expect("active flow invariant");
    let flow = context.flow();
    flow.turn.ordinal == 1
        && flow.turn.phase == PhaseKind::Beginning
        && flow.turn.step == Some(StepKind::Untap)
        && flow.priority == PriorityState::Unavailable
}

pub(super) fn opening_hands_pending(state: &crate::state::MagicState) -> bool {
    in_opening_setup(state)
}

fn priority_window(holder: PlayerId, revision: u64) -> PriorityState {
    PriorityState::Window {
        holder,
        started_with: holder,
        passed: Vec::new(),
        revision: StateRevision(revision),
    }
}

pub(in crate::game) fn with_part(
    before: &TurnMachineState,
    phase: PhaseKind,
    step: Option<StepKind>,
) -> Result<TurnMachineState, EngineFault> {
    let mut after = before.clone();
    after.phase = phase;
    after.step = step;
    after.step_ordinal = after
        .step_ordinal
        .checked_add(1)
        .ok_or(EngineFault::StepOrdinalOverflow)?;
    Ok(after)
}
