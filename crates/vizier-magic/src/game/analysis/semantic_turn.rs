//! Current turn and ordered schedule, sharing the graph's historical namespaces.
use super::Closure;
use crate::game::analysis::semantic_history::History;
use crate::state::{
    ObjectReference, Timestamp, TurnId, TurnMachineState, TurnMapError, TurnMapper,
};
use crate::{SemanticObjectReference, SemanticTimestamp, SemanticTurn, SimulationError};

pub type SemanticTurnState =
    TurnMachineState<SemanticTurn, SemanticTimestamp, SemanticObjectReference>;

pub(super) fn export(
    closure: &mut Closure<'_>,
    history: &mut History,
) -> Result<SemanticTurnState, SimulationError> {
    let engine = closure.engine;
    let turn = &engine.active_flow().turn;
    let count = turn
        .upcoming_turns
        .len()
        .saturating_add(turn.skipped.len())
        .saturating_add(turn.extra_phases.len())
        .saturating_add(turn.pending_skips.len());
    if count > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    turn.try_map_references(&mut Mapper { closure, history })
        .map_err(|error| match error {
            TurnMapError::Binding(error) => error,
            TurnMapError::CollapsedSkippedParts => SimulationError::InvalidObservation,
        })
}

struct Mapper<'a, 'b> {
    closure: &'a mut Closure<'b>,
    history: &'a mut History,
}

impl TurnMapper<TurnId, Timestamp, ObjectReference> for Mapper<'_, '_> {
    type Turn = SemanticTurn;
    type Timestamp = SemanticTimestamp;
    type Reference = SemanticObjectReference;
    type Error = SimulationError;
    fn turn(&mut self, value: &TurnId) -> Result<Self::Turn, Self::Error> {
        self.history.turn(*value)
    }
    fn timestamp(&mut self, value: &Timestamp) -> Result<Self::Timestamp, Self::Error> {
        self.history.timestamp(*value)
    }
    fn reference(&mut self, value: &ObjectReference) -> Result<Self::Reference, Self::Error> {
        self.closure.reference(value)
    }
}
