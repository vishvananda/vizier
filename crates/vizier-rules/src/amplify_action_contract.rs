//! Amplify is an as-enters Magic keyword replacement, with an optional private hand reveal choice.
use super::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        required_capabilities: &[
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::Replacement],
        visibility: ActionVisibility::ControllerPrivate,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
