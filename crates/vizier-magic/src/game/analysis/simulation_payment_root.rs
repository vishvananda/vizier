//! Recreate the viewer's staged cast with production payment commands. No
//! continuation, locked cost, transaction journal or decision ID is copied.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::ObjectId;

use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, AnalysisIdentity, CardPack, MagicEngine, MagicOutcome, ManaAbilityActivation,
};

use super::{ObservedSimulationPosition, SimulationError, SimulationObservation};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    let Some(payment) = &observation.payment else {
        return Ok(());
    };
    let card = observation
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(payment.player))
        .and_then(|zone| {
            zone.known
                .iter()
                .find(|card| card.handle == payment.announcement.source())
        })
        .ok_or(SimulationError::InvalidObservation)?;
    let targeted = observation.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1;
    if !matches!(
        payment.announcement,
        super::SimulationAnnouncement::Spell { .. }
    ) || payment.player != observation.viewer
        || observation.timing.priority_holder != Some(payment.player)
        || card.owner != payment.player
        || pack.has_variable_mana_cost(card.definition)
        || payment.selected.len() > super::MAX_COMBAT_ANALYSIS_PERMANENTS
        || (!targeted
            && (!payment.targets.is_empty()
                || payment.player != observation.timing.active_player
                || !observation.timing.passed.is_empty()
                || observation.combat.is_some()
                || !observation.stack.is_empty()
                || !pack.is_creature(card.definition)))
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    if targeted {
        if payment
            .targets
            .iter()
            .any(|target| matches!(target, super::SimulationStackTarget::DepartedCard(_)))
        {
            return Err(SimulationError::InvalidObservation);
        }
        super::simulation_spell_stack_root::validate_targets(
            pack,
            observation,
            card.definition,
            &payment.targets,
        )?;
    }
    let mut selected = BTreeSet::new();
    for activation in &payment.selected {
        let permanent = observation
            .battlefield
            .iter()
            .find(|card| card.handle == activation.source)
            .ok_or(SimulationError::InvalidObservation)?;
        if !selected.insert(activation.source)
            || permanent.facts.controller != payment.player
            || !permanent.facts.tapped
            || !matches!(permanent.facts.identity, AnalysisIdentity::Card(id) if pack.is_land(id))
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

pub(super) fn prepare(position: &mut ObservedSimulationPosition) {
    let Some(payment) = position.observation.payment.take() else {
        return;
    };
    for card in &mut position.observation.battlefield {
        if payment.selected.iter().any(|a| a.source == card.handle) {
            card.facts.tapped = false;
        }
    }
    for player in &mut position.observation.players {
        if player.id == payment.player {
            player.floating_mana = [0; 6];
        }
    }
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    target: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let Some(payment) = &target.payment else {
        return Ok(());
    };
    let object = *bindings
        .get(&payment.announcement.source())
        .ok_or(SimulationError::InvalidObservation)?;
    let outcome = super::simulation_spell_stack_root::announce(
        engine,
        payment.player,
        object,
        &payment.targets,
        bindings,
        &BTreeMap::new(),
    )?;
    if !matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        return Err(SimulationError::Construction);
    }
    // What the observed payment has staged is staged again: parts of a
    // payment, not commands, which the payment commits as one.
    for activation in &payment.selected {
        let source = *bindings
            .get(&activation.source)
            .ok_or(SimulationError::InvalidObservation)?;
        engine
            .stage_payment(crate::game::PaymentPart::Source(ManaAbilityActivation {
                source,
                ability_ordinal: activation.ordinal,
                mana_kind: activation.mana,
                sacrifice: activation
                    .sacrifice
                    .map(|handle| {
                        bindings
                            .get(&handle)
                            .copied()
                            .ok_or(SimulationError::InvalidObservation)
                    })
                    .transpose()?,
                counters_removed: activation.counters_removed,
            }))
            .map_err(|_| SimulationError::Construction)?;
    }
    // The rebuilt pool holds one mana a unit, in the observed order, so a
    // position is a unit.
    for position in &payment.floating {
        engine
            .stage_payment(crate::game::PaymentPart::Floating(*position))
            .map_err(|_| SimulationError::Construction)?;
    }
    Ok(())
}
