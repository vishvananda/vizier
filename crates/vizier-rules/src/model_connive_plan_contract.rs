//! Contract for an optional subset of previously chosen targets to phase out.

use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::TargetSet],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
