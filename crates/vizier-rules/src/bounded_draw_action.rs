//! Quantity choices precede a bounded sequence of ordinary draw proposals.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::DrawProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        // Evaluation freezes four scalars. The resolution owner bounds the
        // APNAP roster and stages actual draws through the command work budget.
        base_work: 3,
        per_item_work: 0,
    }
}
