//! Scalar decision shapes shared by the engine and recipient projection.

use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingValueDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub expected_revision: StateRevision,
    pub candidates: Vec<crate::state::DecisionValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleValueDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub candidates: Vec<crate::state::DecisionValue>,
    pub labels: Vec<String>,
}
