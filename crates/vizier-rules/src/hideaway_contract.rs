//! Magic's linked, private hideaway procedure.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int, ValueType::Int],
        required_capabilities: &[
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::RulesAuthority,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 2,
    }
}
