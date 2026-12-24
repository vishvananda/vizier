//! A copy effect on permanents (CR 613.2a, 707.2). The operands are the fixed
//! affected set, the copied object, which is at most one, the duration, and
//! whether the copy keeps the ability that resolves (707.9a). The optional
//! definition lists the other copiable exceptions.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::ObjectSet,
            ValueType::ObjectSet,
            ValueType::Duration,
            ValueType::Bool,
        ],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 4,
        per_item_work: 1,
    }
}
