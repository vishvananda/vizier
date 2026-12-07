//! A staged Magic instruction combining public reveal, creature entry and riders.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Region,
            ValueType::Region,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 4,
        per_item_work: 1,
    }
}
