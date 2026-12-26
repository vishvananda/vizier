//! Reconstruct public past spells from declared physical witnesses and retained
//! targets. The only retirement effect admitted here is ordinary countering.
use super::{
    SimulationError, SimulationHypothesis, SimulationObservation, SimulationPastHandle,
    SimulationStackEntry, SimulationStackKind, SimulationStackTarget,
};
use crate::state::{MagicEventKind, TargetRef, ZoneKind};
use crate::{AnalysisHandle, CardPack, MagicEngine};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::ObjectId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Current(usize),
    Past(SimulationPastHandle),
}

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    if observation.past_permanents.len() + observation.past_spells.len()
        > super::MAX_SIMULATION_PAST_OBJECTS
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut handles = observation
        .past_permanents
        .iter()
        .map(|row| row.handle)
        .collect::<BTreeSet<_>>();
    for row in &observation.past_spells {
        if row.handle.0 == 0
            || !handles.insert(row.handle)
            || row.owner != row.controller
            || !observation.players.iter().any(|p| p.id == row.owner)
            || (!pack.is_creature(row.definition)
                && !super::targeted_spell_profile::admitted(pack, row.definition))
        {
            return Err(SimulationError::InvalidObservation);
        }
        super::simulation_spell_stack_root::validate_targets(
            pack,
            observation,
            row.definition,
            &row.targets,
        )?;
    }
    if !handles
        .iter()
        .enumerate()
        .all(|(index, handle)| u64::try_from(index).is_ok_and(|index| handle.0 == index + 1))
    {
        return Err(SimulationError::InvalidObservation);
    }
    // Reachability begins only at actual current stack references. An unrelated
    // row must never authorize reconstruction of another physical incarnation.
    let mut reached = BTreeSet::new();
    let mut frontier = Vec::new();
    for entry in &observation.stack {
        if let SimulationStackKind::ActivatedAbility {
            source: super::SimulationSourceRef::Departed(handle),
            ..
        } = entry.kind
        {
            frontier.push(handle);
        }
        frontier.extend(entry.kind.targets().iter().filter_map(departed));
    }
    while let Some(handle) = frontier.pop() {
        if !handles.contains(&handle) {
            return Err(SimulationError::InvalidObservation);
        }
        if !reached.insert(handle) {
            continue;
        }
        if let Some(row) = observation
            .past_spells
            .iter()
            .find(|row| row.handle == handle)
        {
            frontier.extend(row.targets.iter().filter_map(departed));
        }
    }
    if reached != handles {
        return Err(SimulationError::InvalidObservation);
    }
    order(pack, observation)?;
    Ok(())
}
fn departed(target: &SimulationStackTarget) -> Option<SimulationPastHandle> {
    if let SimulationStackTarget::DepartedCard(handle) = target {
        Some(*handle)
    } else {
        None
    }
}

fn order(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<Vec<Node>, SimulationError> {
    let mut dependencies = BTreeMap::<Node, BTreeSet<Node>>::new();
    let zone = observation
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Stack)
        .ok_or(SimulationError::InvalidObservation)?;
    let mut ordinary = Vec::new();
    for (index, entry) in observation.stack.iter().enumerate() {
        let node = Node::Current(index);
        let mut required = targets_dependencies(observation, entry.kind.targets())?;
        if index > 0 {
            required.insert(Node::Current(index - 1));
        }
        if let SimulationStackKind::Spell { card, .. } = entry.kind {
            let definition = zone
                .known
                .iter()
                .find(|known| known.handle == card)
                .ok_or(SimulationError::InvalidObservation)?
                .definition;
            if !pack.is_instant(definition) {
                ordinary.push((node, entry.controller));
            }
        }
        dependencies.insert(node, required);
    }
    for row in &observation.past_spells {
        dependencies.insert(
            Node::Past(row.handle),
            targets_dependencies(observation, &row.targets)?,
        );
        if !pack.is_instant(row.definition) {
            ordinary.push((Node::Past(row.handle), row.controller));
        }
    }
    // Sorcery-speed announcements require the same current main phase and an
    // empty stack. At most one can be in this unresolved announcement closure.
    if ordinary.len() > 1
        || ordinary.iter().any(|(_, controller)| {
            *controller != observation.timing.active_player
                || observation.combat.is_some()
                || !matches!(
                    observation.timing.phase,
                    crate::state::PhaseKind::PrecombatMain
                        | crate::state::PhaseKind::PostcombatMain
                )
        })
    {
        return Err(SimulationError::InvalidObservation);
    }
    if let Some((first, _)) = ordinary.first() {
        for (node, required) in &mut dependencies {
            if node != first {
                required.insert(*first);
            }
        }
    }
    let mut result = Vec::new();
    while !dependencies.is_empty() {
        let next = dependencies
            .iter()
            .find_map(|(node, required)| required.is_empty().then_some(*node))
            .ok_or(SimulationError::InvalidObservation)?;
        dependencies.remove(&next);
        for required in dependencies.values_mut() {
            required.remove(&next);
        }
        result.push(next);
    }
    Ok(result)
}
fn targets_dependencies(
    observation: &SimulationObservation,
    targets: &[SimulationStackTarget],
) -> Result<BTreeSet<Node>, SimulationError> {
    let mut result = BTreeSet::new();
    for target in targets {
        match target {
            SimulationStackTarget::PresentCard(handle) => {
                if let Some(index) = observation
                    .stack
                    .iter()
                    .position(|entry| entry.handle == *handle)
                {
                    result.insert(Node::Current(index));
                }
            }
            SimulationStackTarget::DepartedCard(handle) => {
                if observation
                    .past_spells
                    .iter()
                    .any(|row| row.handle == *handle)
                {
                    result.insert(Node::Past(*handle));
                } else if !observation
                    .past_permanents
                    .iter()
                    .any(|row| row.handle == *handle)
                {
                    return Err(SimulationError::InvalidObservation);
                }
            }
            SimulationStackTarget::Player(_) => {}
        }
    }
    Ok(result)
}

pub(super) fn sequence(
    pack: &CardPack,
    observation: &SimulationObservation,
    hypothesis: &SimulationHypothesis,
) -> Result<Vec<(SimulationStackEntry, Option<SimulationPastHandle>)>, SimulationError> {
    order(pack, observation)?
        .into_iter()
        .map(|node| match node {
            Node::Current(index) => Ok((observation.stack[index].clone(), None)),
            Node::Past(handle) => {
                let past = observation
                    .past_spells
                    .iter()
                    .find(|row| row.handle == handle)
                    .ok_or(SimulationError::InvalidObservation)?;
                let witness = hypothesis
                    .past_cards
                    .iter()
                    .find(|row| row.past == handle)
                    .ok_or(SimulationError::InvalidHypothesis)?;
                Ok((
                    SimulationStackEntry {
                        handle: witness.current_card,
                        controller: past.controller,
                        kind: SimulationStackKind::Spell {
                            card: witness.current_card,
                            targets: past.targets.clone(),
                        },
                    },
                    Some(handle),
                ))
            }
        })
        .collect()
}

pub(super) fn retire(
    engine: &mut MagicEngine,
    observation: &SimulationObservation,
    hypothesis: &SimulationHypothesis,
    past: &BTreeMap<SimulationPastHandle, ObjectId>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let requests = observation
        .past_spells
        .iter()
        .map(|row| {
            let object = *past.get(&row.handle).ok_or(SimulationError::Construction)?;
            crate::game::zone_move::counter_request(
                engine.rules_query(),
                &TargetRef::Object(object),
            )
            .map_err(|_| SimulationError::Construction)?
            .ok_or(SimulationError::Construction)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if requests.is_empty() {
        return Ok(());
    }
    // The immutable profile excludes counter replacement/rider/trigger effects.
    // This local semantic setup invokes their canonical zone-change owner; it
    // does not invent a resolving counterspell or its historical payment.
    let batch = engine
        .construction_batch(&requests)
        .map_err(|_| SimulationError::Construction)?;
    for row in &observation.past_spells {
        let old = past[&row.handle];
        let successor = batch
            .transitions
            .iter()
            .find(|change| change.old_object == old)
            .and_then(|change| change.successors.first())
            .ok_or(SimulationError::Construction)?
            .object
            .id;
        let witness = hypothesis
            .past_cards
            .iter()
            .find(|witness| witness.past == row.handle)
            .ok_or(SimulationError::InvalidHypothesis)?;
        bindings.insert(witness.current_card, successor);
    }
    super::materialize::setup_commit(engine, vec![MagicEventKind::ZoneChanged(batch)])
}
