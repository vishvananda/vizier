//! Devour is an as-enters Magic keyword replacement, with an optional public sacrifice choice.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        required_capabilities: &[
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
