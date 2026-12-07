//! Announce fixed abilities through the real cost/target machinery. Setup may
//! restore a permitted priority window; it never fabricates ability objects.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::ObjectId;

use crate::{
    AbilityActivation, AnalysisHandle, AnalysisIdentity, CardPack, MagicCommand, MagicEngine,
    MagicOutcome, Target,
};

use super::{
    ObservedSimulationPosition, SimulationError, SimulationObservation, SimulationSourceRef,
    SimulationStackKind, SimulationStackTarget,
};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    let mut sources = BTreeSet::new();
    let mut entries = BTreeSet::new();
    let physical: BTreeSet<_> = observation
        .battlefield
        .iter()
        .map(|card| card.handle)
        .chain(
            observation
                .zones
                .iter()
                .flat_map(|zone| &zone.known)
                .map(|card| card.handle),
        )
        .collect();
    if observation.stack.len() > super::MAX_SIMULATION_STACK_ENTRIES {
        return Err(SimulationError::InvalidObservation);
    }
    for entry in &observation.stack {
        if entry.handle.0 == 0 || !entries.insert(entry.handle) {
            return Err(SimulationError::InvalidObservation);
        }
        let SimulationStackKind::ActivatedAbility {
            source,
            ability_ordinal,
            targets,
        } = &entry.kind
        else {
            continue;
        };
        let [target] = targets.as_slice() else {
            return Err(SimulationError::InvalidObservation);
        };
        if !observation.profile.supports_abilities() || physical.contains(&entry.handle) {
            return Err(SimulationError::UnsupportedProfile);
        }
        let facts = match source {
            SimulationSourceRef::Present(handle) => observation
                .battlefield
                .iter()
                .find(|card| card.handle == *handle)
                .map(|card| &card.facts),
            SimulationSourceRef::Departed(handle) => observation
                .past_permanents
                .iter()
                .find(|card| card.handle == *handle)
                .map(|card| &card.facts),
        }
        .ok_or(SimulationError::InvalidObservation)?;
        let AnalysisIdentity::Card(definition) = facts.identity else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        if !sources.insert(source)
            || !facts.tapped
            || facts.controller != entry.controller
            || !super::fixed_damage_profile::admitted(pack, definition)
            || !pack
                .abilities(definition)
                .iter()
                .any(|ability| ability.ordinal == *ability_ordinal)
        {
            return Err(SimulationError::InvalidObservation);
        }
        match target {
            SimulationStackTarget::Player(player)
                if observation.players.iter().any(|p| p.id == *player) => {}
            SimulationStackTarget::PresentCard(handle)
                if observation.battlefield.iter().any(|p| p.handle == *handle) => {}
            SimulationStackTarget::DepartedCard(handle)
                if observation
                    .past_permanents
                    .iter()
                    .any(|past| past.handle == *handle) => {}
            _ => return Err(SimulationError::InvalidObservation),
        }
    }
    Ok(())
}

pub(super) fn prepare(position: &mut ObservedSimulationPosition, target: &SimulationObservation) {
    for entry in &target.stack {
        if let SimulationStackKind::ActivatedAbility {
            source: SimulationSourceRef::Present(source),
            ..
        } = entry.kind
            && let Some(permanent) = position
                .observation
                .battlefield
                .iter_mut()
                .find(|card| card.handle == source)
        {
            permanent.facts.tapped = false;
        }
    }
}

pub(super) fn before_abilities(target: &SimulationObservation) -> SimulationObservation {
    let mut base = target.clone();
    base.stack
        .retain(|entry| matches!(entry.kind, SimulationStackKind::Spell { .. }));
    base.timing.stack_count = u32::try_from(base.stack.len()).expect("bounded stack");
    base.target_choice = None;
    base
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    past: &BTreeMap<super::SimulationPastHandle, ObjectId>,
) -> Result<(), SimulationError> {
    for entry in &target.stack {
        replay_entry(engine, entry, bindings, past)?;
    }
    if target
        .stack
        .iter()
        .any(|entry| matches!(entry.kind, SimulationStackKind::ActivatedAbility { .. }))
    {
        let holder = target
            .timing
            .priority_holder
            .ok_or(SimulationError::UnsupportedTiming)?;
        super::simulation_activation_root::set_priority(engine, holder, &target.timing.passed)?;
    }
    Ok(())
}

pub(super) fn replay_entry(
    engine: &mut MagicEngine,
    entry: &super::SimulationStackEntry,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    past: &BTreeMap<super::SimulationPastHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let SimulationStackKind::ActivatedAbility {
        source,
        ability_ordinal,
        targets,
    } = &entry.kind
    else {
        return Ok(());
    };
    let [selected] = targets.as_slice() else {
        return Err(SimulationError::InvalidObservation);
    };
    let selected = *selected;
    let source = match *source {
        SimulationSourceRef::Present(source) => *bindings
            .get(&source)
            .ok_or(SimulationError::InvalidObservation)?,
        SimulationSourceRef::Departed(source) => *past
            .get(&source)
            .ok_or(SimulationError::InvalidHypothesis)?,
    };
    super::simulation_activation_root::set_priority(engine, entry.controller, &[])?;
    let activation = AbilityActivation {
        source,
        ability_ordinal: *ability_ordinal,
    };
    let outcome = super::simulation_stack_root::submit(
        engine,
        entry.controller,
        MagicCommand::ActivateAbility { activation },
    )?;
    let MagicOutcome::Suspended(decision) = outcome else {
        return Err(SimulationError::Construction);
    };
    let selected = match selected {
        SimulationStackTarget::Player(player) => Target::Player(player),
        SimulationStackTarget::PresentCard(card) => Target::Object(
            *bindings
                .get(&card)
                .ok_or(SimulationError::InvalidObservation)?,
        ),
        SimulationStackTarget::DepartedCard(card) => {
            Target::Object(*past.get(&card).ok_or(SimulationError::InvalidHypothesis)?)
        }
    };
    let command = decision
        .choose_single(selected)
        .ok_or(SimulationError::Construction)?;
    let outcome = super::simulation_stack_root::submit(engine, entry.controller, command)?;
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        return Err(SimulationError::Construction);
    }
    let object = *engine
        .stack_objects()
        .last()
        .ok_or(SimulationError::Construction)?;
    bindings.insert(entry.handle, object);
    Ok(())
}
