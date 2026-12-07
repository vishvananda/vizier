//! Cascade is a public, resumable exile-and-cast procedure.
use super::{ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[],
        required_capabilities: &[
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 1,
        per_item_work: 1,
    }
}
