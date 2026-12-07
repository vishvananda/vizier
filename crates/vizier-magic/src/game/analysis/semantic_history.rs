//! Shared ordering of recipient-permitted history anchors. Numeric gaps and the
//! private current timestamp cursor never enter the semantic graph.
use std::collections::BTreeMap;

use super::{SemanticObjectReference, SemanticPaymentEvent, SimulationError};
use crate::MagicEngine;
use crate::state::{PermanentState, Timestamp, TurnId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticTimestamp(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticTurn(pub u64);

pub type SemanticPermanentState =
    PermanentState<SemanticObjectReference, SemanticTimestamp, SemanticPaymentEvent, SemanticTurn>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticHistory {
    pub current_turn: SemanticTurn,
    pub turn_started_at: SemanticTimestamp,
    /// Chronological order; handles themselves express identity, not order.
    pub timestamps: Vec<SemanticTimestamp>,
    pub turns: Vec<SemanticTurn>,
}

pub(super) struct History {
    latest_time: Timestamp,
    latest_turn: TurnId,
    times: BTreeMap<Timestamp, SemanticTimestamp>,
    turns: BTreeMap<TurnId, SemanticTurn>,
    start: SemanticTimestamp,
    current: SemanticTurn,
}

impl History {
    pub(super) fn new(engine: &MagicEngine) -> Result<Self, SimulationError> {
        let turn = &engine.active_flow().turn;
        if turn.started_at > engine.state.next_timestamp || turn.turn.0 == 0 {
            return Err(SimulationError::InvalidObservation);
        }
        let start = SemanticTimestamp(1);
        let current = SemanticTurn(1);
        Ok(Self {
            latest_time: engine.state.next_timestamp,
            latest_turn: turn.turn,
            times: BTreeMap::from([(turn.started_at, start)]),
            turns: BTreeMap::from([(turn.turn, current)]),
            start,
            current,
        })
    }

    pub(super) fn timestamp(
        &mut self,
        time: Timestamp,
    ) -> Result<SemanticTimestamp, SimulationError> {
        if time > self.latest_time {
            return Err(SimulationError::InvalidObservation);
        }
        if let Some(handle) = self.times.get(&time) {
            return Ok(*handle);
        }
        if self.times.len() >= 1024 {
            return Err(SimulationError::WorkBudget);
        }
        let handle = SemanticTimestamp(self.times.len() as u64 + 1);
        self.times.insert(time, handle);
        Ok(handle)
    }

    pub(super) fn turn(&mut self, turn: TurnId) -> Result<SemanticTurn, SimulationError> {
        if turn.0 == 0 || turn > self.latest_turn {
            return Err(SimulationError::IncompleteKnowledge);
        }
        if let Some(handle) = self.turns.get(&turn) {
            return Ok(*handle);
        }
        if self.turns.len() >= 1024 {
            return Err(SimulationError::WorkBudget);
        }
        let handle = SemanticTurn(self.turns.len() as u64 + 1);
        self.turns.insert(turn, handle);
        Ok(handle)
    }

    pub(super) fn turn_bindings(&self) -> &BTreeMap<TurnId, SemanticTurn> {
        &self.turns
    }

    pub(super) fn finish(self) -> SemanticHistory {
        SemanticHistory {
            current_turn: self.current,
            turn_started_at: self.start,
            timestamps: self.times.into_values().collect(),
            turns: self.turns.into_values().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_history_bounds_namespaces_and_orders_by_time_not_handle() {
        let mut history = History {
            latest_time: Timestamp(2000),
            latest_turn: TurnId(2000),
            times: BTreeMap::from([(Timestamp(1000), SemanticTimestamp(1))]),
            turns: BTreeMap::from([(TurnId(1000), SemanticTurn(1))]),
            start: SemanticTimestamp(1),
            current: SemanticTurn(1),
        };
        for value in 1..=1024 {
            history.timestamp(Timestamp(value)).unwrap();
            history.turn(TurnId(value)).unwrap();
        }
        assert_eq!(history.timestamp(Timestamp(1000)).unwrap(), history.start);
        assert_eq!(history.turn(TurnId(1000)).unwrap(), history.current);
        assert_eq!(
            history.timestamp(Timestamp(1025)),
            Err(SimulationError::WorkBudget)
        );
        assert_eq!(history.turn(TurnId(1025)), Err(SimulationError::WorkBudget));
        assert_eq!(
            history.timestamp(Timestamp(2001)),
            Err(SimulationError::InvalidObservation)
        );
        assert_eq!(
            history.turn(TurnId(2001)),
            Err(SimulationError::IncompleteKnowledge)
        );
        let history = history.finish();
        assert_eq!(history.timestamps.len(), 1024);
        assert_eq!(history.turns.len(), 1024);
        assert_eq!(history.timestamps[0], SemanticTimestamp(2));
        assert_eq!(history.timestamps[999], history.turn_started_at);
        assert_eq!(history.turns[999], history.current_turn);
    }
}
