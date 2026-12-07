//! Permitted opening facts using the production opening-state vocabulary.

use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, MAX_COMBAT_ANALYSIS_CARDS, SimulationOpeningBottom, state::OpeningHandState,
};
use vizier_protocol::vizier::{analysis::v8 as wire, mtg::v2 as state};

use super::{WireError, WireErrorKind, required, topology};

pub(super) fn encode(value: &SimulationOpeningBottom) -> wire::SimulationOpeningBottom {
    wire::SimulationOpeningBottom {
        player: value.player.0,
        count: value.count,
        begins_on_battlefield: value.begins_on_battlefield,
        candidates: value.candidates.iter().map(|handle| handle.0).collect(),
    }
}

pub(super) fn decode(
    value: wire::SimulationOpeningBottom,
) -> Result<SimulationOpeningBottom, WireError> {
    if value.candidates.len() > MAX_COMBAT_ANALYSIS_CARDS
        || value.count as usize > value.candidates.len()
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    if value.player == 0 || value.candidates.contains(&0) {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(SimulationOpeningBottom {
        player: PlayerId(value.player),
        count: value.count,
        begins_on_battlefield: value.begins_on_battlefield,
        candidates: value.candidates.into_iter().map(AnalysisHandle).collect(),
    })
}

pub(super) fn decode_hand(
    value: Option<state::OpeningHandState>,
) -> Result<OpeningHandState, WireError> {
    let hand = topology::decode_opening_hand(required(value, "simulation.player.opening_hand")?)?;
    if hand.starting_size as usize > MAX_COMBAT_ANALYSIS_CARDS
        || hand.free_mulligans as usize > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    Ok(hand)
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.opening")
}
