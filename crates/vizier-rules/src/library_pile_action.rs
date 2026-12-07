//! The bounded public library window used by a two-pile resolution.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub const MAX_CARDS: u16 = 5;

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Bool],
        required_capabilities: &[
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 3,
    }
}
