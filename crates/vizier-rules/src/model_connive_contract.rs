//! The shared connive action's typed input and suspension contract.

use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player, ValueType::Int],
        required_capabilities: &[
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
