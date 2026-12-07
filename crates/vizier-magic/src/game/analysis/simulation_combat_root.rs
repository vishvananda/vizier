//! Reconstruct current-turn combat through production declarations, not a
//! parallel legality implementation or a copy of the live combat checkpoint.

use std::collections::{BTreeMap, BTreeSet};

use crate::state::{CombatStage, PhaseKind, StepKind};
use crate::{
    AnalysisHandle, BlockAssignment, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome,
};
use vizier_core::{ActorId, ClientCommandId, ObjectId};

use super::{ObservedSimulationPosition, SimulationError, SimulationObservation};

pub(super) fn validate(observation: &SimulationObservation) -> Result<(), SimulationError> {
    if super::simulation_opening_root::active(observation) {
        return Ok(());
    }
    let timing = &observation.timing;
    let players = observation
        .players
        .iter()
        .map(|p| p.id)
        .collect::<BTreeSet<_>>();
    if timing.ordinal == 0
        || !players.contains(&timing.active_player)
        || timing.stack_count as usize != observation.stack.len()
        || timing
            .priority_holder
            .is_some_and(|holder| !players.contains(&holder))
        || timing.passed.len() > 1
        || timing.passed.iter().any(|player| !players.contains(player))
        || timing.combat_active != observation.combat.is_some()
        || timing.priority_holder.is_none() && !timing.passed.is_empty()
        || timing
            .priority_holder
            .is_some_and(|holder| timing.passed.contains(&holder))
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    let Some(combat) = &observation.combat else {
        let ordinary = matches!(
            (timing.phase, timing.step),
            (
                PhaseKind::Beginning,
                Some(StepKind::Upkeep | StepKind::Draw)
            ) | (PhaseKind::PrecombatMain | PhaseKind::PostcombatMain, None)
                | (PhaseKind::Ending, Some(StepKind::End))
        );
        let before_combat = matches!(
            timing.phase,
            PhaseKind::Beginning | PhaseKind::PrecombatMain
        );
        return if ordinary
            && timing.priority_holder.is_some()
            && (!before_combat || observation.players.iter().all(|p| p.attacks_declared == 0))
        {
            Ok(())
        } else {
            Err(SimulationError::UnsupportedTiming)
        };
    };
    if timing.phase != PhaseKind::Combat
        || !matches!(
            timing.step,
            Some(
                StepKind::BeginningOfCombat
                    | StepKind::DeclareAttackers
                    | StepKind::DeclareBlockers
                    | StepKind::CombatDamage
                    | StepKind::EndOfCombat
            )
        )
        || !matches!(
            combat.stage,
            CombatStage::Beginning
                | CombatStage::AttackersDeclared
                | CombatStage::BlockersDeclared
                | CombatStage::Damage
                | CombatStage::Complete
        )
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    if combat.damage_pending
        != (combat.stage == CombatStage::Damage && timing.priority_holder.is_none())
        || (!combat.damage_pending && !combat.assigned_damage.is_empty())
        || (combat.damage_pending && observation.viewer != timing.active_player)
        || combat.assigned_damage.len() > super::MAX_COMBAT_ANALYSIS_PERMANENTS
        || !combat
            .assigned_damage
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    let mut attackers = BTreeSet::new();
    for attack in &combat.attackers {
        let card = observation
            .battlefield
            .iter()
            .find(|card| card.handle == attack.attacker)
            .ok_or(SimulationError::InvalidObservation)?;
        if !attackers.insert(attack.attacker)
            || card.facts.controller != timing.active_player
            || !players.contains(&attack.defender)
            || attack.defender == timing.active_player
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let mut blockers = BTreeSet::new();
    for (blocker, attacker) in &combat.blockers {
        let card = observation
            .battlefield
            .iter()
            .find(|card| card.handle == *blocker)
            .ok_or(SimulationError::InvalidObservation)?;
        if !blockers.insert(*blocker)
            || !attackers.contains(attacker)
            || card.facts.controller == timing.active_player
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

pub(super) fn bootstrap(position: &ObservedSimulationPosition) -> ObservedSimulationPosition {
    let mut result = position.clone();
    if super::simulation_opening_root::active(&position.observation) {
        return result;
    }
    let observation = &mut result.observation;
    observation.timing.priority_holder = Some(observation.timing.active_player);
    observation.timing.passed.clear();
    if observation
        .combat
        .as_ref()
        .is_some_and(super::simulation_damage_root::completed)
    {
        return result;
    }
    observation.timing.combat_active = false;
    if let Some(combat) = observation.combat.take() {
        observation.timing.phase = PhaseKind::PrecombatMain;
        observation.timing.step = None;
        for attack in combat.attackers {
            if let Some(card) = observation
                .battlefield
                .iter_mut()
                .find(|card| card.handle == attack.attacker)
            {
                // In the admitted whole pack no vigilance or alternative tap
                // effect exists on a creature. Production declaration reapplies
                // the attack tap and checks its readiness and defender legality.
                card.facts.tapped = false;
            }
        }
        if observation.profile.supports_abilities() {
            for (blocker, _) in combat.blockers {
                if let Some(card) = observation
                    .battlefield
                    .iter_mut()
                    .find(|card| card.handle == blocker)
                {
                    // A blocker may have tapped after its legal declaration.
                    // Replay that declaration first, then restore its current
                    // public tap fact after announcing the observed abilities.
                    card.facts.tapped = false;
                }
            }
        }
        for player in &mut observation.players {
            player.attacks_declared = 0;
        }
    }
    result
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    if super::simulation_opening_root::active(target) {
        return Ok(());
    }
    for command_id in 0..(16 + super::MAX_COMBAT_ANALYSIS_PERMANENTS as u64) {
        super::simulation_block_status_root::restore(engine, target, bindings)?;
        let mut current = engine.observe_for_simulation(target.viewer)?;
        current.combat = engine.simulation_combat(target.viewer, bindings)?;
        if current.timing == target.timing && current.combat == target.combat {
            return Ok(());
        }
        // A legal mana activation can reset priority to the inactive player.
        // No admitted mechanic reads the preceding priority history. Once the
        // actual phase/combat root is built, initialize its public window.
        let mut public_part = current.timing.clone();
        public_part.priority_holder = target.timing.priority_holder;
        public_part.passed.clone_from(&target.timing.passed);
        if public_part == target.timing
            && current.combat == target.combat
            && current.timing.priority_holder.is_some()
            && let Some(holder) = target.timing.priority_holder
        {
            let event = crate::state::MagicEventKind::PriorityChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: engine.active_flow().priority.clone(),
                after: crate::state::PriorityState::Window {
                    holder,
                    started_with: target.timing.passed.first().copied().unwrap_or(holder),
                    passed: target.timing.passed.clone(),
                    revision: engine.state.revision,
                },
            };
            super::materialize::setup_commit(engine, vec![event])?;
            continue;
        }
        let (player, command) = if let Some(holder) = current.timing.priority_holder {
            (holder, MagicCommand::PassPriority)
        } else {
            let combat = target
                .combat
                .as_ref()
                .ok_or(SimulationError::Construction)?;
            match current.timing.step {
                Some(StepKind::DeclareAttackers) => (
                    target.timing.active_player,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: combat
                            .attackers
                            .iter()
                            .map(|attack| {
                                bindings
                                    .get(&attack.attacker)
                                    .copied()
                                    .ok_or(SimulationError::InvalidObservation)
                            })
                            .collect::<Result<_, _>>()?,
                        defender: target
                            .players
                            .iter()
                            .find(|player| player.id != target.timing.active_player)
                            .ok_or(SimulationError::InvalidObservation)?
                            .id,
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => (
                    target
                        .players
                        .iter()
                        .find(|player| player.id != target.timing.active_player)
                        .ok_or(SimulationError::InvalidObservation)?
                        .id,
                    MagicCommand::DeclareBlockers {
                        blocks: combat
                            .blockers
                            .iter()
                            .map(|(blocker, attacker)| {
                                Ok(BlockAssignment {
                                    blocker: *bindings
                                        .get(blocker)
                                        .ok_or(SimulationError::InvalidObservation)?,
                                    attacker: *bindings
                                        .get(attacker)
                                        .ok_or(SimulationError::InvalidObservation)?,
                                })
                            })
                            .collect::<Result<_, SimulationError>>()?,
                    },
                ),
                Some(StepKind::CombatDamage) if combat.damage_pending => (
                    target.viewer,
                    super::simulation_damage_root::pending_command(target, &current, bindings)?,
                ),
                _ => return Err(SimulationError::Construction),
            }
        };
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(10_000 + command_id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        let mut outcome = engine.submit_tracked(meta, command).outcome;
        for _ in 0..32 {
            if !matches!(outcome, MagicOutcome::WorkYield(_)) {
                break;
            }
            outcome = engine
                .resume_work_tracked()
                .ok_or(SimulationError::Construction)?
                .outcome;
        }
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            return Err(SimulationError::Construction);
        }
    }
    Err(SimulationError::Construction)
}
