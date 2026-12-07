//! Independent witness for a public floating pool. Only admitted fixed one-unit
//! basic sources are used; actual live mana provenance is never read or copied.

use super::{SimulationError, SimulationHypothesis, SimulationObservation};
use crate::state::{MagicEventKind, ManaKind, ObjectRole};
use crate::{
    AnalysisHandle, AnalysisIdentity, MagicCommand, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) type PoolWitness = BTreeMap<PlayerId, Vec<ManaAbilityActivation>>;

pub(super) fn witness(
    engine: &MagicEngine,
    target: &SimulationObservation,
    hypothesis: &SimulationHypothesis,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<PoolWitness, SimulationError> {
    let mut staged = BTreeSet::new();
    let mut selected_order = Vec::new();
    if let Some(payment) = &target.payment {
        for selected in &payment.selected {
            let source = *bindings
                .get(&selected.source)
                .ok_or(SimulationError::InvalidObservation)?;
            staged.insert(source);
            selected_order.push(unit_kind(
                engine,
                ManaAbilityActivation {
                    source,
                    ability_ordinal: selected.ordinal,
                    mana_kind: selected.mana,
                    sacrifice: None,
                    counters_removed: selected.counters_removed,
                },
            )?);
        }
    }
    let mut candidates = Vec::new();
    for card in &target.battlefield {
        if !card.facts.tapped
            || !matches!(card.facts.identity, AnalysisIdentity::Card(id) if engine.pack.is_land(id))
        {
            continue;
        }
        let source = *bindings
            .get(&card.handle)
            .ok_or(SimulationError::InvalidObservation)?;
        if staged.contains(&source) {
            continue;
        }
        let activation = ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        };
        candidates.push((
            card.facts.controller,
            unit_kind(engine, activation)?,
            activation,
        ));
    }
    let mut plan: PoolWitness = BTreeMap::new();
    for pool in &hypothesis.mana_pools {
        let base = if target
            .payment
            .as_ref()
            .is_some_and(|p| p.player == pool.player)
        {
            pool.order
                .strip_suffix(selected_order.as_slice())
                .ok_or(SimulationError::InvalidObservation)?
        } else {
            &pool.order
        };
        for kind in base {
            let index = candidates
                .iter()
                .position(|(player, produced, _)| *player == pool.player && produced == kind)
                .ok_or(SimulationError::Construction)?;
            let (_, _, activation) = candidates.remove(index);
            plan.entry(pool.player).or_default().push(activation);
        }
    }
    Ok(plan)
}

fn unit_kind(
    engine: &MagicEngine,
    activation: ManaAbilityActivation,
) -> Result<ManaKind, SimulationError> {
    let unit = engine
        .mana_unit(activation)
        .ok_or(SimulationError::Construction)?;
    if unit.amount != 1.into()
        || !unit.restrictions.is_empty()
        || unit.cast_only.is_some()
        || !unit.riders.is_empty()
        || unit.snow
        || unit.expires != crate::state::ManaExpiry::Step
    {
        return Err(SimulationError::UnsupportedProfile);
    }
    Ok(unit.kind)
}

pub(super) fn replay(engine: &mut MagicEngine, plan: &PoolWitness) -> Result<(), SimulationError> {
    if plan.is_empty() {
        return Ok(());
    }
    let priority = engine.active_flow().priority.clone();
    for (player, sources) in plan {
        let mut events = Vec::new();
        for activation in sources {
            let ObjectRole::Permanent(before) = &engine
                .rules_query()
                .object(activation.source)
                .ok_or(SimulationError::Construction)?
                .role
            else {
                return Err(SimulationError::Construction);
            };
            let mut after = before.clone();
            after.tapped = false;
            after.tap_state_epoch = engine.state.next_timestamp;
            events.push(MagicEventKind::PermanentChanged {
                object: activation.source,
                before: before.clone(),
                after,
                tapped_by: None,
            });
        }
        events.push(engine.reset_priority_mutation(*player));
        super::materialize::setup_commit(engine, events)?;
        for activation in sources {
            let outcome = super::simulation_stack_root::submit(
                engine,
                *player,
                MagicCommand::ActivateManaAbility {
                    activation: *activation,
                },
            )?;
            if !matches!(outcome, MagicOutcome::Committed(_)) {
                return Err(SimulationError::Construction);
            }
        }
    }
    let event = MagicEventKind::PriorityChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().priority.clone(),
        after: priority,
    };
    super::materialize::setup_commit(engine, vec![event])
}
