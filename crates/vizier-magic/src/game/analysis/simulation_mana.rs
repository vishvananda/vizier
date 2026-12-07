//! Ordered unit pools are hypotheses, constrained by public counts and only
//! the recipient's permitted order. No live source provenance enters this DTO.

use std::collections::BTreeSet;

use crate::state::ManaKind;

use super::{
    MAX_SIMULATION_MANA_UNITS, SimulationError, SimulationHypothesis, SimulationObservation,
    SimulationPlayer,
};

pub(super) const KINDS: [ManaKind; 6] = [
    ManaKind::White,
    ManaKind::Blue,
    ManaKind::Black,
    ManaKind::Red,
    ManaKind::Green,
    ManaKind::Colorless,
];

fn histogram(order: &[ManaKind]) -> [i64; 6] {
    let mut counts = [0; 6];
    for kind in order {
        counts[*kind as usize] += 1;
    }
    counts
}

impl SimulationPlayer {
    pub(crate) fn mana_multiset(&self) -> Result<Vec<ManaKind>, SimulationError> {
        let mut order = Vec::new();
        for (kind, count) in KINDS.into_iter().zip(self.floating_mana) {
            let count = usize::try_from(count).map_err(|_| SimulationError::InvalidObservation)?;
            if count > MAX_SIMULATION_MANA_UNITS - order.len() {
                return Err(SimulationError::InvalidObservation);
            }
            order.extend(std::iter::repeat_n(kind, count));
        }
        Ok(order)
    }
}

impl SimulationObservation {
    pub(crate) fn validate_mana_knowledge(&self) -> Result<(), SimulationError> {
        let mut total = 0;
        for player in &self.players {
            let count = player.mana_multiset()?.len();
            if count > MAX_SIMULATION_MANA_UNITS - total {
                return Err(SimulationError::InvalidObservation);
            }
            total += count;
            match &player.known_mana_order {
                Some(order)
                    if player.id == self.viewer
                        && order.len() == count
                        && histogram(order) == player.floating_mana => {}
                None if player.id != self.viewer => {}
                _ => return Err(SimulationError::InvalidObservation),
            }
        }
        Ok(())
    }

    pub(super) fn validate_mana_hypothesis(
        &self,
        hypothesis: &SimulationHypothesis,
    ) -> Result<(), SimulationError> {
        if hypothesis.mana_pools.len() != self.players.len() {
            return Err(SimulationError::InvalidHypothesis);
        }
        let mut players = BTreeSet::new();
        let mut total = 0;
        for pool in &hypothesis.mana_pools {
            let player = self
                .players
                .iter()
                .find(|player| player.id == pool.player)
                .ok_or(SimulationError::InvalidHypothesis)?;
            if !players.insert(pool.player)
                || pool.order.len() > MAX_SIMULATION_MANA_UNITS - total
                || histogram(&pool.order) != player.floating_mana
                || player
                    .known_mana_order
                    .as_ref()
                    .is_some_and(|known| known != &pool.order)
            {
                return Err(SimulationError::InvalidHypothesis);
            }
            total += pool.order.len();
        }
        Ok(())
    }
}
