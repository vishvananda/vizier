//! Contracts for bounded counter movement and allocation.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Object,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[super::Capability::CounterChangeProposal],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}

/// A spell, an activated ability and a triggered ability can each move a
/// named number of counters.
/// The counter operand of a transfer that moves the counters of every kind
/// (rule 122.5). No counter kind has this tag, and the count is not read.
pub const EVERY_COUNTER_KIND: i64 = -1;

pub(super) const fn transfer_contract() -> ActionContract {
    ActionContract {
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..contract()
    }
}

pub(super) const fn chosen_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Target,
            ValueType::CounterKind,
            ValueType::Int,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..contract()
    }
}

pub(super) const fn duplicate_departed_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Target],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        ..contract()
    }
}

pub(super) const fn another_of_each_contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target],
        ..duplicate_departed_contract()
    }
}

pub(crate) const fn adjust_existing_contract() -> crate::ActionContract {
    use crate::{
        ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
    };

    ActionContract {
        inputs: &[ValueType::Target, ValueType::Player],
        required_capabilities: &[
            Capability::TargetValidation,
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 3,
    }
}

pub(super) const fn distribution_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::Int,
            ValueType::Int,
        ],
        required_capabilities: &[
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution, ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 3,
    }
}

pub(super) const fn chosen_removal_contract() -> ActionContract {
    chosen_counters_contract(&[
        ValueType::Player,
        ValueType::ObjectSet,
        ValueType::Int,
        ValueType::Int,
    ])
}

pub(super) const fn chosen_move_contract() -> ActionContract {
    chosen_counters_contract(&[
        ValueType::Player,
        ValueType::ObjectSet,
        ValueType::Target,
        ValueType::Int,
        ValueType::Int,
    ])
}

const fn chosen_counters_contract(inputs: &'static [ValueType]) -> ActionContract {
    ActionContract {
        inputs,
        required_capabilities: &[
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution, ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 2,
        per_item_work: 3,
    }
}
