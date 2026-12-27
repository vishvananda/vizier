//! Which phase follows each phase, with added phases and steps (CR 500.8,
//! 500.9) and skipped steps, phases and turns (CR 500.11, 614.10).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_rules::{AddedPhaseSet, TurnSkipPart};

use super::{UntapStepPlan, with_part};
use crate::game::boundary::BoundaryTransition;
use crate::game::command::faulted;
use crate::game::turn_preparation::PreparedTurnAdvance;
use crate::game::turn_queries::UntapQuery;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CombatId, CombatStage, CombatState, MagicEventKind, ObjectReference, PhaseGrant, PhaseKind,
    RuleTag, RulesSource, StepKind, Timestamp, TurnMachineState, TurnSkip,
};

pub(in crate::game) fn has_skip(
    turn: &TurnMachineState,
    player: PlayerId,
    part: TurnSkipPart,
) -> bool {
    turn.schedule().is_some_and(|schedule| {
        schedule
            .pending_skips
            .contains_key(&TurnSkip { player, part })
    })
}

/// Records `count` more occurrences for the player to skip.
pub(in crate::game) fn add_skips(
    turn: &mut TurnMachineState,
    player: PlayerId,
    part: TurnSkipPart,
    count: u16,
) -> Result<(), EngineFault> {
    let pending = turn
        .schedule_mut()
        .pending_skips
        .entry(TurnSkip { player, part })
        .or_insert(0);
    *pending = pending
        .checked_add(count)
        .ok_or(EngineFault::TurnOverflow)?;
    Ok(())
}

/// Uses one pending skip of this kind, if there is one.
pub(super) fn take_skip(
    skips: &mut std::collections::BTreeMap<TurnSkip, u16>,
    player: PlayerId,
    part: TurnSkipPart,
) -> bool {
    let key = TurnSkip { player, part };
    let Some(pending) = skips.get_mut(&key) else {
        return false;
    };
    *pending -= 1;
    if *pending == 0 {
        skips.remove(&key);
    }
    true
}

/// Starts and ends the control of a combat phase as the phase changes.
pub(in crate::game) fn control_phase(
    turn: &mut TurnMachineState,
    active: Option<PlayerId>,
    before: PhaseKind,
    after: PhaseKind,
) {
    // A later main phase exists only while the schedule holds its grant.
    if before == PhaseKind::PostcombatMain && turn.schedule.is_some() {
        turn.past_second_main = true;
    }
    let (Some(player), Some(schedule)) = (active, turn.schedule.as_deref_mut()) else {
        return;
    };
    crate::state::PlayerControl::change_phase(&mut schedule.controls, player, before, after);
}

/// Turn-bounded schedule entries end with the turn, and "their next turn"
/// becomes this turn when the player's turn starts.
pub(super) fn begin_turn(turn: &mut TurnMachineState, player: PlayerId) {
    turn.past_second_main = false;
    let Some(schedule) = turn.schedule.as_deref_mut() else {
        return;
    };
    schedule.extra_phases.clear();
    schedule.resume_phase = None;
    schedule.phase_upkeep_only = false;
    crate::state::PlayerControl::begin_turn(&mut schedule.controls, player);
    // The turn that begins is the next turn of its player.
    let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut schedule.turns_after_next)
        .into_iter()
        .partition(|grant| grant.player == player);
    schedule.turns_after_next = waiting;
    for grant in due {
        schedule.upcoming_turns.push_front(grant);
    }
    schedule.pending_skips.retain(|skip, _| match skip.part {
        TurnSkipPart::CombatPhaseThisTurn | TurnSkipPart::AllCombatPhasesThisTurn => false,
        TurnSkipPart::Turn
        | TurnSkipPart::UntapStep
        | TurnSkipPart::DrawStep
        | TurnSkipPart::CombatPhase
        | TurnSkipPart::AllCombatPhasesNextTurn => true,
    });
    if schedule
        .pending_skips
        .remove(&TurnSkip {
            player,
            part: TurnSkipPart::AllCombatPhasesNextTurn,
        })
        .is_some()
    {
        schedule.pending_skips.insert(
            TurnSkip {
                player,
                part: TurnSkipPart::AllCombatPhasesThisTurn,
            },
            1,
        );
    }
    turn.normalize_schedule();
}

/// Whether the combat phase about to start is skipped. The affected player
/// orders the replacements (CR 616.1); a one-time skip is used first, which
/// leaves no later combat phase exposed.
fn skips_combat(turn: &mut TurnMachineState, active: Option<PlayerId>) -> bool {
    let Some(player) = active else {
        return false;
    };
    let Some(schedule) = turn.schedule.as_deref_mut() else {
        return false;
    };
    let skipped = take_skip(
        &mut schedule.pending_skips,
        player,
        TurnSkipPart::CombatPhase,
    ) || schedule.pending_skips.contains_key(&TurnSkip {
        player,
        part: TurnSkipPart::AllCombatPhasesThisTurn,
    }) || take_skip(
        &mut schedule.pending_skips,
        player,
        TurnSkipPart::CombatPhaseThisTurn,
    );
    if skipped {
        turn.normalize_schedule();
    }
    skipped
}

/// The phase that starts when the current one ends, and whether it holds only
/// an upkeep step. `normal` follows in the
/// printed turn order. Each pass uses one added phase or the saved printed
/// phase, so the loop runs at most the number of added phases plus two times.
fn next_phase(
    turn: &mut TurnMachineState,
    mut normal: PhaseKind,
    active: Option<PlayerId>,
) -> (PhaseKind, bool) {
    if turn.schedule.is_none() {
        return (normal, false);
    }
    loop {
        let extra = turn
            .schedule
            .as_deref_mut()
            .and_then(|schedule| schedule.extra_phases.pop_front());
        if let Some(grant) = extra {
            turn.schedule_mut().resume_phase.get_or_insert(normal);
            // A departed player has no untap step or draw step to take.
            if grant.phase == PhaseKind::Beginning && !grant.upkeep_only && active.is_none() {
                continue;
            }
            if grant.phase != PhaseKind::Combat || !skips_combat(turn, active) {
                turn.normalize_schedule();
                return (grant.phase, grant.upkeep_only);
            }
        } else {
            let next = turn
                .schedule
                .as_deref_mut()
                .and_then(|schedule| schedule.resume_phase.take())
                .unwrap_or(normal);
            if next != PhaseKind::Combat || !skips_combat(turn, active) {
                turn.normalize_schedule();
                return (next, false);
            }
            normal = PhaseKind::PostcombatMain;
        }
    }
}

/// Adds phases directly after the current one. The newest addition occurs
/// first (CR 500.8).
pub(in crate::game) fn add_phases(
    turn: &mut TurnMachineState,
    (phases, count): (AddedPhaseSet, u32),
    source: &ObjectReference,
    created_at: Timestamp,
) -> Result<(), EngineFault> {
    let (in_main_phase, in_ending_phase) = match turn.phase {
        PhaseKind::PrecombatMain | PhaseKind::PostcombatMain => (true, false),
        PhaseKind::Beginning | PhaseKind::Combat => (false, false),
        PhaseKind::Ending => (false, true),
    };
    // Later entries of this list occur first.
    let added: &[PhaseKind] = match phases {
        // No transition leads from the ending phase to a combat phase.
        AddedPhaseSet::Combat | AddedPhaseSet::Beginning if in_ending_phase => {
            return Err(EngineFault::UnsupportedTurnBoundary);
        }
        AddedPhaseSet::Combat => &[PhaseKind::Combat],
        // "After this main phase" adds nothing outside a main phase.
        AddedPhaseSet::CombatAndMain if in_main_phase => {
            &[PhaseKind::PostcombatMain, PhaseKind::Combat]
        }
        AddedPhaseSet::CombatAfterMain if in_main_phase => &[PhaseKind::Combat],
        // The entry stands for an end step; `leave_end_step` takes it.
        AddedPhaseSet::End if turn.step == Some(StepKind::End) => &[PhaseKind::Ending],
        AddedPhaseSet::CombatAndMain | AddedPhaseSet::CombatAfterMain | AddedPhaseSet::End => &[],
        AddedPhaseSet::Upkeep | AddedPhaseSet::Beginning => &[PhaseKind::Beginning],
    };
    // The schedule is bounded state; a larger count faults.
    let total = added.len().saturating_mul(count as usize);
    if total.saturating_add(turn.extra_phases_len()) > crate::state::MAXIMUM_STATE_ITEMS {
        return Err(EngineFault::TurnOverflow);
    }
    for _ in 0..count {
        for phase in added {
            turn.schedule_mut().extra_phases.push_front(PhaseGrant {
                phase: *phase,
                upkeep_only: phases == AddedPhaseSet::Upkeep,
                source: source.clone(),
                created_at,
            });
        }
    }
    Ok(())
}

impl MagicEngine {
    pub(super) fn leave_combat(
        &self,
        transition: &BoundaryTransition,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        self.cleanup_combat_effects(transition, mutations);
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: self.active_flow().combat.clone().map(Box::new),
            after: None,
        });
    }

    /// Whether the phase that is ending is followed by an added beginning
    /// phase that has its untap step.
    pub(in crate::game) fn added_beginning_pending(&self) -> bool {
        let turn = &self.active_flow().turn;
        turn.step != Some(StepKind::Cleanup)
            && self.active_player().is_some()
            && turn
                .schedule()
                .and_then(|schedule| schedule.extra_phases.front())
                .is_some_and(|grant| grant.phase == PhaseKind::Beginning && !grant.upkeep_only)
    }

    /// The untap step of an added beginning phase: phasing and the rules
    /// that stop untapping apply again (rules 502.1 to 502.3), and no turn
    /// starts.
    pub(super) fn added_untap_plan(&self) -> Result<UntapStepPlan, EngineFault> {
        let before = self.active_flow().turn.clone();
        let player = self
            .active_player()
            .ok_or(EngineFault::UnsupportedTurnBoundary)?;
        // The phase of the turn order that follows the added phases.
        let normal = match before.phase {
            PhaseKind::PrecombatMain => PhaseKind::Combat,
            PhaseKind::Combat => PhaseKind::PostcombatMain,
            PhaseKind::PostcombatMain => PhaseKind::Ending,
            PhaseKind::Beginning => PhaseKind::PrecombatMain,
            PhaseKind::Ending => return Err(EngineFault::UnsupportedTurnBoundary),
        };
        let mut scheduled = before.clone();
        next_phase(&mut scheduled, normal, Some(player));
        control_phase(
            &mut scheduled,
            Some(player),
            before.phase,
            PhaseKind::Beginning,
        );
        let mut step_removed = false;
        if let Some(schedule) = scheduled.schedule.as_deref_mut() {
            step_removed = take_skip(&mut schedule.pending_skips, player, TurnSkipPart::UntapStep);
            schedule.phase_upkeep_only = false;
        }
        scheduled.normalize_schedule();
        let untap_turn = with_part(&scheduled, PhaseKind::Beginning, Some(StepKind::Untap))?;
        let mut upkeep_turn = with_part(&untap_turn, PhaseKind::Beginning, Some(StepKind::Upkeep))?;
        upkeep_turn.record_upkeep_start(self.state.next_timestamp);
        let mut advance = PreparedTurnAdvance {
            before: Vec::new(),
            cleanup: Vec::new(),
            between: Vec::new(),
            untap_expirations: Vec::new(),
            phasing: Vec::new(),
            query_state: None,
            event_count: 0,
        };
        let (skip_untap, restrictions) =
            self.prepare_untap_advance(&mut advance, player, step_removed)?;
        let query = UntapQuery::new(self, advance.query_state.as_deref());
        let (limits, optional_sources) = if skip_untap {
            (Vec::new(), Vec::new())
        } else {
            (
                self.untap_limits(&restrictions, player),
                query.optional_untap_sources(player, &restrictions)?,
            )
        };
        Ok(UntapStepPlan {
            turn_id: before.turn,
            cleanup_turn: before,
            untap_turn,
            upkeep_turn,
            restrictions,
            next: player,
            granted: None,
            skip_untap,
            limits,
            optional_sources,
            added: true,
            advance,
        })
    }

    fn set_in_motion_events(
        &self,
        player: vizier_core::PlayerId,
    ) -> Result<Option<MagicEventKind>, EngineFault> {
        let Some(request) = crate::game::variant_deck::set_in_motion(self.rules_query(), player)
        else {
            return Ok(None);
        };
        Ok(Some(MagicEventKind::ZoneChanged(
            self.zone_batch(&[request])
                .map_err(|_| EngineFault::ZoneChange)?,
        )))
    }

    pub(super) fn enter_precombat_main(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        self.leave_phase(meta, PhaseKind::PrecombatMain, false)
    }

    pub(super) fn begin_combat(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        self.leave_phase(meta, PhaseKind::Combat, false)
    }

    pub(super) fn enter_postcombat_main(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        self.leave_phase(meta, PhaseKind::PostcombatMain, false)
    }

    pub(super) fn enter_end_step(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        self.leave_phase(meta, PhaseKind::Ending, false)
    }

    /// Ends an end step: an added end step follows (CR 500.9), and else the
    /// turn goes on to its cleanup step.
    pub(super) fn leave_end_step(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        if self.active_flow().turn.schedule.is_none()
            && let Some(outcome) = self.try_commit_settled_turn_advance(meta)
        {
            return outcome;
        }
        self.leave_end_step_slow(meta)
    }

    #[cold]
    #[inline(never)]
    fn leave_end_step_slow(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let added = self.active_flow().turn.schedule().and_then(|schedule| {
            schedule
                .extra_phases
                .iter()
                .position(|grant| grant.phase == PhaseKind::Ending)
        });
        let Some(added) = added else {
            return self.advance_turn(meta);
        };
        let holder = self.priority_starter();
        let before_turn = self.active_flow().turn.clone();
        let mut scheduled = before_turn.clone();
        if let Some(schedule) = scheduled.schedule.as_deref_mut() {
            schedule.extra_phases.remove(added);
            scheduled.normalize_schedule();
        }
        let after_turn = match with_part(&scheduled, PhaseKind::Ending, Some(StepKind::End)) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        let mut mutations = Vec::new();
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        if let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations) {
            return faulted(error);
        }
        mutations.push(self.priority_after_passes(holder));
        self.commit(meta, RulesSource::Rule(RuleTag(24)), mutations)
    }

    /// Ends the current phase and starts the next one. `skipped_draw` uses the
    /// pending skip of the draw step that this transition passes over.
    pub(super) fn leave_phase(
        &mut self,
        meta: MagicCommandMeta,
        normal: PhaseKind,
        skipped_draw: bool,
    ) -> MagicOutcome {
        self.leave_phase_with(meta, normal, skipped_draw, Vec::new())
    }

    /// `leave_phase` with events that happen as the phase ends.
    pub(super) fn leave_phase_with(
        &mut self,
        meta: MagicCommandMeta,
        normal: PhaseKind,
        skipped_draw: bool,
        along: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        let holder = self.priority_starter();
        let active = self.active_player();
        let before_turn = self.active_flow().turn.clone();
        let mut scheduled = before_turn.clone();
        if skipped_draw
            && let Some(player) = active
            && let Some(schedule) = scheduled.schedule.as_deref_mut()
        {
            take_skip(&mut schedule.pending_skips, player, TurnSkipPart::DrawStep);
            scheduled.normalize_schedule();
        }
        let (next, upkeep_only) = next_phase(&mut scheduled, normal, active);
        control_phase(&mut scheduled, active, before_turn.phase, next);
        // A whole beginning phase starts with its untap step, which can ask
        // for choices before anything changes.
        if next == PhaseKind::Beginning && !upkeep_only {
            return match self.added_untap_plan() {
                Ok(plan) => self.run_untap_step(meta, plan),
                Err(error) => faulted(error),
            };
        }
        // A fact of the phase that starts, so that it ends with the phase.
        if upkeep_only || scheduled.schedule().is_some() {
            scheduled.schedule_mut().phase_upkeep_only = upkeep_only;
            scheduled.normalize_schedule();
        }
        let (step, rule) = match next {
            PhaseKind::PrecombatMain => (None, RuleTag(13)),
            PhaseKind::Combat => (Some(StepKind::BeginningOfCombat), RuleTag(20)),
            PhaseKind::PostcombatMain => (None, RuleTag(23)),
            PhaseKind::Ending => (Some(StepKind::End), RuleTag(24)),
            PhaseKind::Beginning if upkeep_only => (Some(StepKind::Upkeep), RuleTag(25)),
            PhaseKind::Beginning => return faulted(EngineFault::UnsupportedTurnBoundary),
        };
        let defenders = if next == PhaseKind::Combat {
            let defenders = active
                .map(|player| self.legal_defenders(player))
                .unwrap_or_default();
            if active.is_some() && defenders.is_empty() {
                return faulted(EngineFault::CombatHasNoDefender);
            }
            defenders
        } else {
            Vec::new()
        };
        let mut after_turn = match with_part(&scheduled, next, step) {
            Ok(value) => value,
            Err(code) => return faulted(code),
        };
        if step == Some(StepKind::Upkeep) {
            after_turn.record_upkeep_start(self.state.next_timestamp);
        }
        let settled_phase = along.is_empty()
            && before_turn.schedule.is_none()
            && self.settled_isolated_phase_ready()
            && (before_turn.step != Some(StepKind::Upkeep)
                || !self.state.has_objects_with_designations());
        let mut mutations = along;
        if before_turn.step == Some(StepKind::Upkeep)
            && !settled_phase
            && let Some(player) = active
        {
            mutations.extend(self.clear_upkeep_combat_history(player));
        }
        let leaves_combat = before_turn.phase == PhaseKind::Combat;
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        if leaves_combat {
            if settled_phase {
                mutations.push(MagicEventKind::CombatChanged {
                    game: self.state.active_game_id(),
                    flow: self.active_flow_id(),
                    before: self.active_flow().combat.clone().map(Box::new),
                    after: None,
                });
            } else {
                self.leave_combat(&transition, &mut mutations);
            }
        } else if !settled_phase && matches!(next, PhaseKind::Ending | PhaseKind::Beginning) {
            // "Until your next end step" or upkeep ends as that step begins.
            self.append_duration_expirations(&self.state, &transition, &mut mutations);
        }
        if next == PhaseKind::PrecombatMain
            && !settled_phase
            && let Some(player) = active
        {
            match crate::game::saga::advance_lore(self.rules_query(), player) {
                Ok(lore) => mutations.extend(lore),
                Err(error) => return faulted(error),
            }
            // Rule 703.4g.
            match self.roll_to_visit_events(player) {
                Ok(events) => mutations.extend(events),
                Err(error) => return faulted(error),
            }
            // Rule 904.9 is a turn-based action of the same moment.
            match self.set_in_motion_events(player) {
                Ok(events) => mutations.extend(events),
                Err(error) => return faulted(error),
            }
        }
        if next == PhaseKind::Combat {
            mutations.push(MagicEventKind::CombatChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: None,
                after: active
                    .map(|active| CombatState {
                        id: CombatId(self.state.next_transaction.0),
                        phase_owner: active,
                        attacking_players: vec![active],
                        defending_players: defenders,
                        player_attacks: std::collections::BTreeSet::new(),
                        declared_defenders: std::collections::BTreeSet::new(),
                        had_attackers: false,
                        stage: CombatStage::Beginning,
                        attackers: Vec::new(),
                        blockers: Vec::new(),
                        damage_step: None,
                    })
                    .map(Box::new),
            });
        }
        if !settled_phase
            && let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations)
        {
            return faulted(error);
        }
        mutations.push(self.priority_after_passes(holder));
        if settled_phase {
            return self.commit_settled_isolated_events(meta, &RulesSource::Rule(rule), mutations);
        }
        self.commit(meta, RulesSource::Rule(rule), mutations)
    }
}
