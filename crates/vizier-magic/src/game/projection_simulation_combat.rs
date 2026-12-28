//! Public combat relations and recipient-owned pending damage assignments.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{
    CombatDamageRecipient, CombatStage, DefenderRef, ObjectReference, PriorityState,
};
use crate::{
    AnalysisHandle, MagicEngine, SimulationAttacker, SimulationCombat, SimulationDamage,
    SimulationError, SimulationTarget, ViewerProjection,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    pub(in crate::game) fn simulation_combat(
        &self,
        viewer: PlayerId,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<SimulationCombat>, SimulationError> {
        let mut projection = ViewerProjection::new(viewer, 1);
        let Some(combat) = self.project_combat(&mut projection) else {
            return Ok(None);
        };
        let handle = |visible| {
            projection
                .resolve(visible)
                .and_then(|object| bound(bindings, object).ok())
                .ok_or(SimulationError::IncompleteKnowledge)
        };
        let mut attackers = combat
            .attackers
            .iter()
            .map(|attack| {
                Ok(SimulationAttacker {
                    attacker: handle(attack.attacker)?,
                    defender: attack.defender,
                    block_status: self.simulation_block_status(
                        projection
                            .resolve(attack.attacker)
                            .ok_or(SimulationError::IncompleteKnowledge)?,
                    )?,
                })
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        attackers.sort_by_key(|attack| (attack.attacker, attack.defender));
        let mut blockers = combat
            .blockers
            .iter()
            .flat_map(|block| {
                block
                    .attackers
                    .iter()
                    .map(|attacker| Ok((handle(block.blocker)?, handle(*attacker)?)))
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        blockers.sort();
        let damage_pending = combat.stage == CombatStage::Damage
            && self.active_flow().priority == PriorityState::Unavailable;
        let assigned_damage = if damage_pending {
            self.simulation_assigned_damage(viewer, bindings)?
        } else {
            Vec::new()
        };
        Ok(Some(SimulationCombat {
            stage: combat.stage,
            attackers,
            blockers,
            damage_pending,
            assigned_damage,
        }))
    }

    fn simulation_block_status(
        &self,
        attacker: ObjectId,
    ) -> Result<crate::SimulationBlockStatus, SimulationError> {
        let assignment = self
            .active_flow()
            .combat
            .as_ref()
            .and_then(|combat| {
                combat
                    .attackers
                    .iter()
                    .find(|entry| entry.attacker == attacker)
            })
            .ok_or(SimulationError::IncompleteKnowledge)?;
        Ok(match assignment.block_status {
            crate::state::BlockStatus::Unblocked => crate::SimulationBlockStatus::Unblocked,
            crate::state::BlockStatus::BecameBlocked { .. } => {
                crate::SimulationBlockStatus::Blocked
            }
        })
    }

    fn simulation_assigned_damage(
        &self,
        viewer: PlayerId,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Vec<SimulationDamage>, SimulationError> {
        let combat = self
            .active_flow()
            .combat
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?;
        let authorities = self
            .combat_damage_authorities(combat)
            .map_err(|_| SimulationError::UnsupportedProfile)?;
        let mut assigned = Vec::new();
        for assignment in combat
            .damage_step
            .as_ref()
            .into_iter()
            .flat_map(|step| &step.assignments)
        {
            // A source's chooser knows their own committed partial choice. An
            // opponent's still-unresolved choice is uniformly absent, including
            // its existence/count; never condition admission on those records.
            if authorities.get(&assignment.source) != Some(&viewer) {
                continue;
            }
            let source = bound(bindings, assignment.source)?;
            for division in &assignment.recipients {
                let target = match division.recipient {
                    CombatDamageRecipient::Object(ObjectReference::Live(object)) => {
                        SimulationTarget::Card(bound(bindings, object)?)
                    }
                    CombatDamageRecipient::Defender(DefenderRef::Player(player)) => {
                        SimulationTarget::Player(player)
                    }
                    CombatDamageRecipient::Object(ObjectReference::LastKnown(_))
                    | CombatDamageRecipient::Defender(
                        DefenderRef::Planeswalker(_) | DefenderRef::Battle(_),
                    ) => return Err(SimulationError::IncompleteKnowledge),
                };
                assigned.push(SimulationDamage {
                    source,
                    target,
                    amount: division.amount.get(),
                });
            }
        }
        assigned.sort();
        Ok(assigned)
    }
}

fn bound(
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    object: ObjectId,
) -> Result<AnalysisHandle, SimulationError> {
    bindings
        .iter()
        .find_map(|(handle, bound)| (*bound == object).then_some(*handle))
        .ok_or(SimulationError::IncompleteKnowledge)
}
