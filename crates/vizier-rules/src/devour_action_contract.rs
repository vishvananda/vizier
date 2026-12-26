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

/// As `contract`, with the quality of what is devoured as a third number.
pub(super) const fn named() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int, ValueType::Int],
        ..contract()
    }
}

/// The entry answers give the count, so no number is an input.
pub(super) const fn per_devoured() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        ..contract()
    }
}

/// The entry exile of cards: which cards, and one or any number of them.
pub(super) const fn exiled_cards() -> ActionContract {
    ActionContract {
        required_capabilities: &[Capability::PlayerDecision, Capability::ZoneMoveProposal],
        ..named()
    }
}

/// An operation of an entry and how the permanent reads it: the producer and
/// its number, the reader and its number.
pub(super) const fn entry_result() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ],
        ..contract()
    }
}
