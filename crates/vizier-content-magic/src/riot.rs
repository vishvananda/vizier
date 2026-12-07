//! Typed declaration and decision contract for CR 702.136.
use crate::{StaticOperation, StoredIntegerChoice};
use vizier_rules::{ActionKind, Operation, Program};

/// Reserved from ordinary Oracle chosen-number slots.
pub const COUNTER_CHOICE_SLOT: u16 = u16::MAX;

/// Decode through the existing strict integer-entry grammar.
#[must_use]
pub fn decode(program: &Program) -> Option<StaticOperation> {
    let mut integer = program.clone();
    let mut found = false;
    for operation in &mut integer.operations {
        if let Operation::ApplyAction { kind, .. } = operation {
            if *kind != ActionKind::Riot {
                return None;
            }
            *kind = ActionKind::ChooseEntryObjectInteger;
            found = true;
        }
    }
    (found && crate::decode_entry_stored_integer(&integer).ok().flatten() == Some(choice(1)))
        .then_some(StaticOperation::Riot)
}

/// Independent instances commute: choose how many put counters on the entrant.
/// Any remaining instance grants haste. No instance can produce both outcomes.
#[must_use]
pub const fn choice(instances: u32) -> StoredIntegerChoice {
    StoredIntegerChoice {
        slot: COUNTER_CHOICE_SLOT,
        minimum: 0,
        maximum: instances as i64,
        optional: false,
    }
}
