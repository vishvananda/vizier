//! The Lesson branch of CR 701.48 uses a private physical-card choice.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player],
        required_capabilities: &[Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 1,
    }
}
