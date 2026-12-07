//! Admission and independent initialization of public opening-round state.
use crate::state::{OpeningHandState, OpeningHandStatus, PhaseKind, StepKind, ZoneKind};
use crate::{MagicEngine, SimulationError, SimulationObservation};
use vizier_core::{ActorId, ClientCommandId, PlayerId};

pub(super) fn active(observation: &SimulationObservation) -> bool {
    observation.players.iter().any(|player| {
        !matches!(
            player.opening_hand.status,
            OpeningHandStatus::Kept | OpeningHandStatus::PregameFinished
        )
    }) || (observation.timing.phase == PhaseKind::Beginning
        && observation.timing.step == Some(StepKind::Untap))
}

pub(super) fn validate(observation: &SimulationObservation) -> Result<(), SimulationError> {
    let maximum_cards = u32::try_from(super::MAX_COMBAT_ANALYSIS_CARDS)
        .map_err(|_| SimulationError::InvalidObservation)?;
    if observation.players.iter().any(|player| {
        !player.opening_hand.is_valid()
            || player.opening_hand.starting_size > maximum_cards
            || player.opening_hand.free_mulligans != 0
    }) {
        return Err(SimulationError::InvalidObservation);
    }
    if !active(observation) {
        return if observation.opening_bottom.is_none() {
            Ok(())
        } else {
            Err(SimulationError::InvalidObservation)
        };
    }
    if observation.timing.ordinal != 1
        || observation.timing.phase != PhaseKind::Beginning
        || observation.timing.step != Some(StepKind::Untap)
        || observation.timing.priority_holder.is_some()
        || !observation.timing.passed.is_empty()
        || observation.combat.is_some()
        || !observation.stack.is_empty()
        || observation.payment.is_some()
        || observation.cleanup.is_some()
        || observation.players.iter().any(|player| {
            player.floating_mana != [0; 6]
                || player.lands_played != 0
                || player.cards_drawn != 0
                || player.spells_cast != 0
                || player.attacks_declared != 0
        })
    {
        return Err(SimulationError::UnsupportedTiming);
    }
    for player in &observation.players {
        let state = player.opening_hand;
        let hand = observation
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(player.id))
            .ok_or(SimulationError::InvalidObservation)?;
        let count = if state.status == OpeningHandStatus::Bottoming {
            state.starting_size
        } else {
            state.starting_size.saturating_sub(state.bottom_count())
        };
        if hand.count > count
            || (state.status != OpeningHandStatus::PregameFinished && hand.count != count)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    if let Some(bottom) = &observation.opening_bottom {
        let player = observation
            .players
            .iter()
            .find(|player| player.id == bottom.player)
            .ok_or(SimulationError::InvalidObservation)?;
        let hand = observation
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(bottom.player))
            .ok_or(SimulationError::InvalidObservation)?;
        if bottom.player != observation.viewer
            || (if bottom.begins_on_battlefield {
                player.opening_hand.status != OpeningHandStatus::Kept
                    || bottom.count as usize != bottom.candidates.len()
            } else {
                player.opening_hand.status != OpeningHandStatus::Bottoming
                    || bottom.count != player.opening_hand.bottom_count()
                    || bottom.count == 0
                    || bottom.candidates.len() != hand.known.len()
            })
            || hand.known.len() != hand.count as usize
            || !bottom.candidates.windows(2).all(|pair| pair[0] < pair[1])
            || bottom
                .candidates
                .iter()
                .any(|handle| !hand.known.iter().any(|card| card.handle == *handle))
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

pub(super) fn initial_states(
    observation: &SimulationObservation,
) -> Vec<(PlayerId, OpeningHandState)> {
    observation
        .players
        .iter()
        .map(|player| (player.id, player.opening_hand))
        .collect()
}

/// Generated setup cursors are discarded during construction and recreated by
/// the production owner only after all semantic facts are installed. No past
/// command or deduplication record is invented for this initial pending choice.
pub(super) fn finalize(
    engine: &mut MagicEngine,
    observation: &SimulationObservation,
) -> Result<bool, SimulationError> {
    if !active(observation) {
        return Ok(false);
    }
    engine.in_flight = None;
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(0),
        player: observation.viewer,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    crate::game::mulligan_choice::begin_pending(engine, meta)
        .map_err(|_| SimulationError::Construction)
}
