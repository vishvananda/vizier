//! The active flow's priority window. Holders and passes are public; the
//! window's revision is a local decision fence and stays out of the graph.
use crate::MagicEngine;
use crate::state::PriorityState;
use vizier_core::{PlayerId, StateRevision};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticPriorityState {
    Unavailable,
    TriggerPlacement {
        holder: PlayerId,
    },
    Window {
        holder: PlayerId,
        started_with: PlayerId,
        passed: Vec<PlayerId>,
    },
}

impl SemanticPriorityState {
    /// The local window, fenced at `revision`.
    #[must_use]
    pub fn local(&self, revision: StateRevision) -> PriorityState {
        match self {
            Self::Unavailable => PriorityState::Unavailable,
            Self::TriggerPlacement { holder } => {
                PriorityState::TriggerPlacement { holder: *holder }
            }
            Self::Window {
                holder,
                started_with,
                passed,
            } => PriorityState::Window {
                holder: *holder,
                started_with: *started_with,
                passed: passed.clone(),
                revision,
            },
        }
    }
}

pub(super) fn export(engine: &MagicEngine) -> SemanticPriorityState {
    match &engine.active_flow().priority {
        PriorityState::Unavailable => SemanticPriorityState::Unavailable,
        PriorityState::TriggerPlacement { holder } => {
            SemanticPriorityState::TriggerPlacement { holder: *holder }
        }
        PriorityState::Window {
            holder,
            started_with,
            passed,
            revision: _,
        } => SemanticPriorityState::Window {
            holder: *holder,
            started_with: *started_with,
            passed: passed.clone(),
        },
    }
}
