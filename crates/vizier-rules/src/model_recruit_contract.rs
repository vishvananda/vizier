//! CR 701.70 composes the existing draw, discard and creation procedures.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Definition, ValueType::Player],
        required_capabilities: &[
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CreateTokenProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 3,
        per_item_work: 1,
    }
}
