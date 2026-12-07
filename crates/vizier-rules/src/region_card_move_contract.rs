//! Optional public selection of one matching graveyard card for topdeck movement.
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
        ],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 4,
        per_item_work: 1,
    }
}
