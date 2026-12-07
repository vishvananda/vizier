//! Optional card from the source's exact Craft links, after an ordered prefix.

use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 1,
        per_item_work: 1,
    }
}
