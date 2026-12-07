//! Turn-state identity mapping for the recipient graph codec.

use super::{
    Local, ObjectReference, Semantic, SemanticObjectReference, SemanticTimestamp, SemanticTurn,
    WireError, Wired, ids, invalid,
};
use vizier_magic::SemanticTurnState;
use vizier_magic::state::{TurnMachineState, TurnMapError, TurnMapper};

impl TurnMapper<SemanticTurn, SemanticTimestamp, SemanticObjectReference> for Local {
    type Turn = vizier_magic::state::TurnId;
    type Timestamp = vizier_magic::state::Timestamp;
    type Reference = ObjectReference;
    type Error = WireError;
    fn turn(&mut self, value: &SemanticTurn) -> Wired<Self::Turn> {
        Ok(ids::turn(*value))
    }
    fn timestamp(&mut self, value: &SemanticTimestamp) -> Wired<Self::Timestamp> {
        Ok(ids::timestamp(*value))
    }
    fn reference(&mut self, value: &SemanticObjectReference) -> Wired<ObjectReference> {
        ids::reference(value)
    }
}

impl TurnMapper<vizier_magic::state::TurnId, vizier_magic::state::Timestamp, ObjectReference>
    for Semantic
{
    type Turn = SemanticTurn;
    type Timestamp = SemanticTimestamp;
    type Reference = SemanticObjectReference;
    type Error = WireError;
    fn turn(&mut self, value: &vizier_magic::state::TurnId) -> Wired<Self::Turn> {
        Ok(ids::semantic_turn(*value))
    }
    fn timestamp(&mut self, value: &vizier_magic::state::Timestamp) -> Wired<Self::Timestamp> {
        Ok(ids::semantic_timestamp(*value))
    }
    fn reference(&mut self, value: &ObjectReference) -> Wired<SemanticObjectReference> {
        ids::semantic_reference(value)
    }
}

fn turn_error(error: TurnMapError<WireError>) -> WireError {
    match error {
        TurnMapError::Binding(error) => error,
        TurnMapError::CollapsedSkippedParts => invalid("graph.turn"),
    }
}

pub(super) fn turn(value: &SemanticTurnState) -> Wired<TurnMachineState> {
    value.try_map_references(&mut Local).map_err(turn_error)
}

pub(super) fn semantic_turn(value: &TurnMachineState) -> Wired<SemanticTurnState> {
    value.try_map_references(&mut Semantic).map_err(turn_error)
}
