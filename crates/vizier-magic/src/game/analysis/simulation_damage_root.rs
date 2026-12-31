//! Regular damage roots in the closed printed profile. Completed damage has no
//! future history consumer: initialize current survivors and never deal it again.
//! Pending choices are replayed through production assignment validation.
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus, BlockerAssignment, CombatId,
    CombatStage, CombatState, DamageStepKind, DamageStepState, DefenderRef, MagicEventKind,
};
use crate::{
    AnalysisHandle, CombatDamageChoice, CombatDamageTarget, MagicCommand, MagicEngine,
    SimulationCombat, SimulationError, SimulationObservation, SimulationTarget,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn completed(combat: &SimulationCombat) -> bool {
    matches!(combat.stage, CombatStage::Damage | CombatStage::Complete) && !combat.damage_pending
}

pub(super) fn initialize(
    engine: &MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<Option<MagicEventKind>, SimulationError> {
    let Some(combat) = target.combat.as_ref().filter(|combat| completed(combat)) else {
        return Ok(None);
    };
    let sequence = engine.state.next_event;
    let active = target.timing.active_player;
    let defenders = target
        .players
        .iter()
        .filter(|player| player.id != active)
        .map(|player| player.id)
        .collect();
    let mut after = CombatState {
        id: CombatId(target.timing.ordinal),
        phase_owner: active,
        attacking_players: vec![active],
        defending_players: defenders,
        player_attacks: std::collections::BTreeSet::new(),
        declared_defenders: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: combat.stage,
        attackers: combat
            .attackers
            .iter()
            .map(|attack| {
                Ok(AttackerAssignment {
                    attacker: object(bindings, attack.attacker)?,
                    controller: active,
                    origin: AttackOrigin::Declared,
                    declared_defender: DefenderRef::Player(attack.defender),
                    current_defender: Some(DefenderRef::Player(attack.defender)),
                    defending_player: attack.defender,
                    declared_at: sequence,
                    block_status: match attack.block_status {
                        crate::SimulationBlockStatus::Unblocked => BlockStatus::Unblocked,
                        crate::SimulationBlockStatus::Blocked => {
                            BlockStatus::BecameBlocked { event: sequence }
                        }
                    },
                    band: None,
                    blockers_seen: std::collections::BTreeSet::new(),
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        blockers: combat
            .blockers
            .iter()
            .map(|(blocker, attacker)| {
                let observed = target
                    .battlefield
                    .iter()
                    .find(|card| card.handle == *blocker)
                    .ok_or(SimulationError::InvalidObservation)?;
                Ok(BlockerAssignment {
                    blocker: object(bindings, *blocker)?,
                    controller: observed.facts.controller,
                    attackers: vec![object(bindings, *attacker)?],
                    origin: BlockOrigin::Declared,
                    declared_at: sequence,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        // No first/double strike, triggers, blockers-seen effects or past damage
        // consumers exist in the admitted closure. Historical dead references
        // are intentionally not invented. Normal commands leave this step.
        damage_step: Some(Box::new(DamageStepState {
            kind: DamageStepKind::Regular,
            assignment_phase: crate::state::DamageAssignmentPhase::default(),
            first_step_occurred: false,
            first_step_non_strikers: Vec::new(),
            assignments: Vec::new(),
        })),
    };
    after.record_blockers();
    Ok(Some(MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().combat.clone(),
        after: Some(vizier_core::Shared::new(after)),
    }))
}

pub(super) fn pending_command(
    target: &SimulationObservation,
    current: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<MagicCommand, SimulationError> {
    let expected = target
        .combat
        .as_ref()
        .ok_or(SimulationError::Construction)?;
    let present = current
        .combat
        .as_ref()
        .ok_or(SimulationError::Construction)?;
    let source = expected
        .assigned_damage
        .iter()
        .find(|row| {
            !present
                .assigned_damage
                .iter()
                .any(|assigned| assigned.source == row.source)
        })
        .ok_or(SimulationError::Construction)?
        .source;
    let assignments = expected
        .assigned_damage
        .iter()
        .filter(|row| row.source == source)
        .map(|row| {
            let recipient = match row.target {
                SimulationTarget::Card(card) => CombatDamageTarget::Object(object(bindings, card)?),
                SimulationTarget::Player(player) => CombatDamageTarget::Player(player),
            };
            Ok(CombatDamageChoice {
                source: object(bindings, source)?,
                recipient,
                amount: row.amount,
            })
        })
        .collect::<Result<_, SimulationError>>()?;
    Ok(MagicCommand::AssignCombatDamage { assignments })
}

fn object(
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    handle: AnalysisHandle,
) -> Result<ObjectId, SimulationError> {
    bindings
        .get(&handle)
        .copied()
        .ok_or(SimulationError::InvalidObservation)
}
