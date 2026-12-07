//! Recreate a recipient-owned announcement through production. A live decision
//! cursor is never an input to this independent constructor.

use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use crate::{
    AbilityActivation, AnalysisHandle, AnalysisIdentity, CardPack, MagicCommand, MagicEngine,
    MagicOutcome, SimulationAnnouncement,
};

use super::{SimulationError, SimulationObservation, SimulationProfileId};

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    let Some(choice) = &observation.target_choice else {
        return Ok(());
    };
    if !observation.profile.supports_abilities()
        || observation.payment.is_some()
        || observation.cleanup.is_some()
        || observation.opening_bottom.is_some()
        || choice.player != observation.viewer
        || Some(choice.player) != observation.timing.priority_holder
        || choice.candidates.len() > super::MAX_SIMULATION_TARGET_CANDIDATES
        || !choice.candidates.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Err(SimulationError::InvalidObservation);
    }
    match choice.announcement {
        SimulationAnnouncement::Spell { card } => {
            let source = observation
                .zones
                .iter()
                .filter(|zone| {
                    zone.kind == crate::state::ZoneKind::Hand && zone.owner == Some(choice.player)
                })
                .flat_map(|zone| &zone.known)
                .find(|known| known.handle == card)
                .ok_or(SimulationError::InvalidObservation)?;
            if observation.profile != SimulationProfileId::DeclaredTargetedSpellsV1
                || source.owner != choice.player
                || !super::targeted_spell_profile::admitted(pack, source.definition)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        SimulationAnnouncement::ActivatedAbility {
            source,
            ability_ordinal,
        } => {
            let card = observation
                .battlefield
                .iter()
                .find(|card| card.handle == source)
                .ok_or(SimulationError::InvalidObservation)?;
            let AnalysisIdentity::Card(definition) = card.facts.identity else {
                return Err(SimulationError::IncompleteKnowledge);
            };
            if card.facts.controller != choice.player
                || card.facts.tapped
                || !super::fixed_damage_profile::admitted(pack, definition)
                || !pack
                    .abilities(definition)
                    .iter()
                    .any(|ability| ability.ordinal == ability_ordinal)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    Ok(())
}

pub(super) fn replay(
    engine: &mut MagicEngine,
    observation: &SimulationObservation,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let Some(choice) = &observation.target_choice else {
        return Ok(());
    };
    let object = *bindings
        .get(&choice.announcement.source())
        .ok_or(SimulationError::InvalidObservation)?;
    let command = match choice.announcement {
        SimulationAnnouncement::Spell { .. } => MagicCommand::CastSpell { object },
        SimulationAnnouncement::ActivatedAbility {
            ability_ordinal, ..
        } => MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal,
            },
        },
    };
    let outcome = super::simulation_stack_root::submit(engine, choice.player, command)?;
    if !matches!(outcome, MagicOutcome::Suspended(_)) {
        return Err(SimulationError::Construction);
    }
    Ok(())
}

pub(super) fn set_priority(
    engine: &mut MagicEngine,
    holder: PlayerId,
    passed: &[PlayerId],
) -> Result<(), SimulationError> {
    let after = crate::state::PriorityState::Window {
        holder,
        started_with: passed.first().copied().unwrap_or(holder),
        passed: passed.to_vec(),
        revision: engine.state.revision,
    };
    let event = crate::state::MagicEventKind::PriorityChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().priority.clone(),
        after,
    };
    super::materialize::setup_commit(engine, vec![event])
}
