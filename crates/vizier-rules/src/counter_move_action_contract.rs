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

pub(super) const fn copied_kinds_contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::ObjectSet,
        ],
        allowed_program_kinds: &[ProgramKind::Resolution],
        ..distribution_contract()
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

/// The chooser, recipients, donor incarnation and counter kind.
pub(super) const fn distribute_moved_contract() -> ActionContract {
    chosen_counters_contract(&[
        ValueType::Player,
        ValueType::ObjectSet,
        ValueType::Object,
        ValueType::Int,
    ])
}

pub(super) const fn chosen_move_of_kind_contract() -> ActionContract {
    chosen_counters_contract(&[
        ValueType::Player,
        ValueType::ObjectSet,
        ValueType::Target,
        ValueType::Int,
        ValueType::Int,
        ValueType::Int,
    ])
}

/// Chooser, eligible holders, counter-kind runtime tag, minimum, maximum.
pub(super) const fn chosen_removal_of_kind_contract() -> ActionContract {
    chosen_counters_contract(&[
        ValueType::Player,
        ValueType::ObjectSet,
        ValueType::Int,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ActionKind;

    #[test]
    fn divided_move_contract_uses_a_donor_and_an_untargeted_set() {
        let action = ActionKind::DistributeMovedCounters;
        assert_eq!(ActionKind::from_tag(1203), Some(action));
        assert_eq!(action.tag(), 1203);
        assert_eq!(
            action.contract().inputs,
            &[
                ValueType::Player,
                ValueType::ObjectSet,
                ValueType::Object,
                ValueType::Int,
            ]
        );
        assert_eq!(
            action.contract().suspension,
            ActionSuspension::TypedContinuation
        );
        assert_eq!(
            action.contract().required_capabilities,
            chosen_move_contract().required_capabilities
        );
    }

    #[test]
    fn named_kind_move_has_stable_tag_and_choice_contract() {
        let kind = ActionKind::MoveChosenCountersOfKind;
        assert_eq!(kind.tag(), 1175);
        assert_eq!(ActionKind::from_tag(1175), Some(kind));
        let contract = kind.contract();
        assert_eq!(
            contract.inputs,
            &[
                ValueType::Player,
                ValueType::ObjectSet,
                ValueType::Target,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ]
        );
        assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
        assert_eq!(
            contract.required_capabilities,
            chosen_move_contract().required_capabilities
        );
        assert_eq!(
            contract.allowed_program_kinds,
            chosen_move_contract().allowed_program_kinds
        );
    }
}

#[cfg(test)]
mod removal_of_kind_tests {
    use super::*;

    #[test]
    fn named_removal_has_a_public_bounded_continuation_contract() {
        let action = crate::ActionKind::RemoveChosenCountersOfKind;
        assert_eq!(action.tag(), 1176);
        assert_eq!(crate::ActionKind::from_tag(1176), Some(action));
        let contract = action.contract();
        assert_eq!(
            contract.inputs,
            &[
                ValueType::Player,
                ValueType::ObjectSet,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ]
        );
        assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
        assert_eq!(contract.visibility, ActionVisibility::Public);
        assert!(
            contract
                .required_capabilities
                .contains(&Capability::PlayerDecision)
        );
        assert!(
            contract
                .required_capabilities
                .contains(&Capability::CounterChangeProposal)
        );
        assert!(
            contract
                .allowed_program_kinds
                .contains(&ProgramKind::Resolution)
        );
        assert!(
            contract
                .allowed_program_kinds
                .contains(&ProgramKind::TriggerResolution)
        );
    }
}
