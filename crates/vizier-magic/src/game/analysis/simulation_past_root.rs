//! Hypothesis-owned past incarnations. A witness reuses an existing physical
//! card, and ordinary state-based actions create its independent local LKI.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::ObjectId;

use crate::state::{
    DamageState, GameInt, MagicEventKind, ObjectRole, RegionReorderEvent, ZoneKind,
};
use crate::{AnalysisHandle, AnalysisIdentity, CardPack, MagicEngine, SimulationPermanent};

use super::{
    ObservedSimulationPosition, SimulationError, SimulationHypothesis, SimulationObservation,
    SimulationPastHandle, SimulationSourceRef, SimulationStackKind, SimulationStackTarget,
};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    let targeted = observation.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1;
    if !targeted && !observation.past_spells.is_empty() {
        return Err(SimulationError::UnsupportedProfile);
    }
    if targeted {
        super::simulation_past_spells_root::validate(pack, observation)?;
    }
    let rows = &observation.past_permanents;
    if rows.len() > super::MAX_SIMULATION_PAST_PERMANENTS
        || (!rows.is_empty() && !observation.profile.supports_abilities())
    {
        return Err(SimulationError::UnsupportedProfile);
    }
    let mut expected = BTreeSet::new();
    for entry in &observation.stack {
        if let SimulationStackKind::ActivatedAbility {
            source, targets, ..
        } = &entry.kind
        {
            if let SimulationSourceRef::Departed(past) = source {
                expected.insert(*past);
            }
            for target in targets {
                if let SimulationStackTarget::DepartedCard(past) = target {
                    expected.insert(*past);
                }
            }
        }
    }
    let mut actual = BTreeSet::new();
    for (index, past) in rows.iter().enumerate() {
        let facts = &past.facts;
        let AnalysisIdentity::Card(definition) = facts.identity else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        if (!targeted
            && past.handle.0
                != u64::try_from(index).map_err(|_| SimulationError::InvalidObservation)? + 1)
            || !actual.insert(past.handle)
            || !pack.is_creature(definition)
            || pack.base_power_toughness(definition) != facts.power.zip(facts.toughness)
            || facts.owner != facts.controller
            || !observation
                .players
                .iter()
                .any(|player| player.id == facts.owner)
            || facts.face_down
            || facts.phased_out
            || !facts.counters.is_empty()
            || facts
                .toughness
                .is_none_or(|toughness| toughness <= 0 || facts.damage < toughness)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    if !targeted && expected != actual {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

pub(super) fn validate_hypothesis(
    observation: &SimulationObservation,
    hypothesis: &SimulationHypothesis,
) -> Result<(), SimulationError> {
    if hypothesis.past_cards.len()
        != observation.past_permanents.len() + observation.past_spells.len()
    {
        return Err(SimulationError::InvalidHypothesis);
    }
    let mut seen = BTreeSet::new();
    let mut cards = BTreeSet::new();
    for witness in &hypothesis.past_cards {
        let (owner, definition) = if let Some(past) = observation
            .past_permanents
            .iter()
            .find(|past| past.handle == witness.past)
        {
            let AnalysisIdentity::Card(definition) = past.facts.identity else {
                return Err(SimulationError::InvalidHypothesis);
            };
            (past.facts.owner, definition)
        } else {
            let past = observation
                .past_spells
                .iter()
                .find(|past| past.handle == witness.past)
                .ok_or(SimulationError::InvalidHypothesis)?;
            (past.owner, past.definition)
        };
        let physical = observation
            .zones
            .iter()
            .filter(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(owner))
            .flat_map(|zone| &zone.known)
            .find(|card| card.handle == witness.current_card)
            .ok_or(SimulationError::InvalidHypothesis)?;
        if !seen.insert(witness.past)
            || !cards.insert(witness.current_card)
            || physical.definition != definition
            || physical.owner != owner
        {
            return Err(SimulationError::InvalidHypothesis);
        }
    }
    Ok(())
}

pub(super) fn prepare(
    position: &mut ObservedSimulationPosition,
    hypothesis: &mut SimulationHypothesis,
) -> Result<(), SimulationError> {
    for witness in &hypothesis.past_cards {
        if let Some(past) = position
            .observation
            .past_spells
            .iter()
            .find(|past| past.handle == witness.past)
        {
            let zone = hypothesis
                .zones
                .iter_mut()
                .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(past.owner))
                .ok_or(SimulationError::InvalidHypothesis)?;
            let index = zone
                .cards
                .iter()
                .position(|card| card.known_handle == Some(witness.current_card))
                .ok_or(SimulationError::InvalidHypothesis)?;
            let card = zone.cards.remove(index);
            hypothesis
                .zones
                .iter_mut()
                .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(past.owner))
                .ok_or(SimulationError::InvalidHypothesis)?
                .cards
                .push(card);
            continue;
        }
        let past = position
            .observation
            .past_permanents
            .iter()
            .find(|past| past.handle == witness.past)
            .ok_or(SimulationError::InvalidHypothesis)?;
        let zone = hypothesis
            .zones
            .iter_mut()
            .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(past.facts.owner))
            .ok_or(SimulationError::InvalidHypothesis)?;
        let index = zone
            .cards
            .iter()
            .position(|card| card.known_handle == Some(witness.current_card))
            .ok_or(SimulationError::InvalidHypothesis)?;
        zone.cards.remove(index);
        let mut facts = past.facts.clone();
        // Damage is installed only after announcements, at the retirement
        // boundary. Otherwise SBA would remove this source before it can act.
        facts.damage = 0;
        facts.tapped = if position.observation.stack.iter().any(|entry| matches!(entry.kind, SimulationStackKind::ActivatedAbility {source:SimulationSourceRef::Departed(handle),..} if handle==past.handle)) {false} else {past.facts.tapped};
        position.observation.battlefield.push(SimulationPermanent {
            handle: witness.current_card,
            facts,
            controlled_since_turn_start: past.controlled_since_turn_start,
        });
    }
    Ok(())
}

pub(super) fn objects(
    hypothesis: &SimulationHypothesis,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<BTreeMap<SimulationPastHandle, ObjectId>, SimulationError> {
    hypothesis
        .past_cards
        .iter()
        .map(|witness| {
            Ok((
                witness.past,
                *bindings
                    .get(&witness.current_card)
                    .ok_or(SimulationError::Construction)?,
            ))
        })
        .collect()
}

pub(super) fn retire(
    engine: &mut MagicEngine,
    observation: &SimulationObservation,
    hypothesis: &SimulationHypothesis,
    past_objects: &BTreeMap<SimulationPastHandle, ObjectId>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let mut components = BTreeMap::new();
    let mut mutations = Vec::new();
    for past in &observation.past_permanents {
        let object = *past_objects
            .get(&past.handle)
            .ok_or(SimulationError::Construction)?;
        let state = engine
            .rules_query()
            .object(object)
            .ok_or(SimulationError::Construction)?;
        let component = state
            .representation
            .card_like()
            .and_then(|card| card.components().first().copied())
            .ok_or(SimulationError::Construction)?;
        components.insert(past.handle, component);
        let ObjectRole::Permanent(before) = &state.role else {
            return Err(SimulationError::Construction);
        };
        let mut after = before.clone();
        after.tapped = past.facts.tapped;
        after.damage = DamageState {
            marked: GameInt::new(past.facts.damage),
            deathtouch_sources: Vec::new(),
            last_marked_at: Some(engine.state.next_event),
        };
        mutations.push(MagicEventKind::PermanentChanged {
            object,
            before: before.clone(),
            after,
            tapped_by: None,
        });
    }
    if mutations.is_empty() {
        return Ok(());
    }
    // Shared SBA, zone transitions and reference remapping retire the observed
    // lethal state. No hypothetical killing spell or DamageDealt is invented.
    super::materialize::setup_commit(engine, mutations)?;
    for witness in hypothesis
        .past_cards
        .iter()
        .filter(|witness| components.contains_key(&witness.past))
    {
        let object = engine
            .state
            .components
            .get(components[&witness.past])
            .and_then(|component| component.current_object)
            .ok_or(SimulationError::Construction)?;
        if engine.rules_query().object(object).is_none_or(|object| {
            engine
                .active_game()
                .regions
                .get(object.location.region)
                .is_none_or(|region| region.kind != ZoneKind::Graveyard)
        }) {
            return Err(SimulationError::Construction);
        }
        bindings.insert(witness.current_card, object);
    }
    if observation.past_spells.is_empty() {
        restore_graveyard_order(engine, observation, bindings)
    } else {
        Ok(())
    }
}

pub(super) fn restore_graveyard_order(
    engine: &mut MagicEngine,
    observation: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let mut mutations = Vec::new();
    for zone in observation
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Graveyard)
    {
        let location = engine.location(zone.kind, zone.owner);
        let region = engine
            .active_game()
            .regions
            .get(location.region)
            .ok_or(SimulationError::Construction)?;
        let mut positions = zone.positions.iter().collect::<Vec<_>>();
        positions.sort_by_key(|position| position.index);
        let mut after = positions
            .iter()
            .map(|position| {
                bindings
                    .get(&position.card)
                    .copied()
                    .ok_or(SimulationError::Construction)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if region.order == crate::state::RegionOrder::TopAtStart {
            after.reverse();
        }
        if region.loose_objects.as_slice() == after.as_slice() {
            continue;
        }
        mutations.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: engine.state.active_game_id(),
            region: region.id,
            before: region.loose_objects.to_vec(),
            affected: after.clone(),
            after,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region
                .identity_epoch
                .checked_add(1)
                .ok_or(SimulationError::Construction)?,
        }));
    }
    if !mutations.is_empty() {
        super::materialize::setup_commit(engine, mutations)?;
    }
    Ok(())
}
