//! Restore the public persistent blocked fact after replaying surviving pairs.
//! The admitted profiles cannot query historical blocker incarnations. Current
//! pairs/history remain owned by production declaration and zone-change rules.

use super::{SimulationBlockStatus, SimulationError, SimulationObservation};
use crate::state::{BlockStatus, CombatStage, MagicEventKind};
use crate::{AnalysisHandle, MagicEngine};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    if !target.profile.supports_abilities() {
        return Ok(());
    }
    let Some(expected) = &target.combat else {
        return Ok(());
    };
    let Some(before) = engine.active_flow().combat.clone() else {
        return Ok(());
    };
    if before.stage != expected.stage
        || !matches!(
            before.stage,
            CombatStage::BlockersDeclared | CombatStage::Damage | CombatStage::Complete
        )
    {
        return Ok(());
    }
    let mut after = before.clone();
    let mut changed = false;
    for attack in &expected.attackers {
        let object = *bindings
            .get(&attack.attacker)
            .ok_or(SimulationError::Construction)?;
        let Some(actual) = after
            .attackers
            .iter_mut()
            .find(|row| row.attacker == object)
        else {
            return Ok(());
        };
        match (actual.block_status, attack.block_status) {
            (BlockStatus::Unblocked, SimulationBlockStatus::Blocked) => {
                actual.block_status = BlockStatus::BecameBlocked {
                    event: engine.state.next_event,
                };
                changed = true;
            }
            (BlockStatus::BecameBlocked { .. }, SimulationBlockStatus::Unblocked) => {
                return Err(SimulationError::InvalidObservation);
            }
            _ => {}
        }
    }
    if changed {
        super::materialize::setup_commit(
            engine,
            vec![MagicEventKind::CombatChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: Some(Box::new(before)),
                after: Some(Box::new(after)),
            }],
        )?;
    }
    Ok(())
}

/// A surviving blocker may have tapped after declaration even when its ability
/// has already resolved. Setup restores the observed current fact without
/// manufacturing the unavailable activation or damage history.
pub(super) fn restore_tapped_blockers(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    if !target.profile.supports_abilities() {
        return Ok(());
    }
    let Some(combat) = &target.combat else {
        return Ok(());
    };
    let mut events = Vec::new();
    for (blocker, _) in &combat.blockers {
        let card = target
            .battlefield
            .iter()
            .find(|card| card.handle == *blocker)
            .ok_or(SimulationError::InvalidObservation)?;
        if !card.facts.tapped {
            continue;
        }
        let object = *bindings.get(blocker).ok_or(SimulationError::Construction)?;
        let crate::state::ObjectRole::Permanent(before) = &engine
            .rules_query()
            .object(object)
            .ok_or(SimulationError::Construction)?
            .role
        else {
            return Err(SimulationError::Construction);
        };
        if before.tapped {
            continue;
        }
        let mut after = before.clone();
        after.tapped = true;
        after.tap_state_epoch = engine.state.next_timestamp;
        events.push(MagicEventKind::PermanentChanged {
            object,
            before: before.clone(),
            after,
            tapped_by: None,
        });
    }
    if !events.is_empty() {
        super::materialize::setup_commit(engine, events)?;
    }
    Ok(())
}
