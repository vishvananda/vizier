//! The zone that a countered card goes to when an effect replaces its owner's
//! graveyard (rule 701.6a).
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

/// The destination operand of a countered spell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterDestination {
    Exile,
    OwnersHand,
    LibraryTop,
    LibraryBottom,
}

impl CounterDestination {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Exile => 1,
            Self::OwnersHand => 2,
            Self::LibraryTop => 3,
            Self::LibraryBottom => 4,
        }
    }

    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Exile),
            2 => Some(Self::OwnersHand),
            3 => Some(Self::LibraryTop),
            4 => Some(Self::LibraryBottom),
            _ => None,
        }
    }
}

/// Operands: the countered object and the [`CounterDestination`].
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 2,
        per_item_work: 1,
    }
}
