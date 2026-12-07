//! Typed command contract for milling every player and choosing a public arrival.

use std::collections::BTreeSet;

use crate::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, Operation, Program,
    ProgramKind, Register, ValueType,
};

const REQUIRED: [Capability; 4] = [
    Capability::RegionQuery,
    Capability::ZoneMoveProposal,
    Capability::CandidateSelection,
    Capability::PlayerDecision,
];

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Player, ValueType::Int],
        required_capabilities: &REQUIRED,
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 1,
        per_item_work: 1,
    }
}

/// Begin a simultaneous mill, then place one eligible public arrival under
/// the controller's control if any exists. The action owns the intervening
/// committed receipt, rather than searching the resulting graveyards.
#[must_use]
pub fn program(count: u16) -> Option<Program> {
    if !(1..=crate::MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let chooser = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let mut required = BTreeSet::from(REQUIRED);
    required.insert(Capability::CoreAction(
        ActionKind::MillAllThenReturnEvenCreature,
    ));
    Some(Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![chooser],
        captures: Vec::new(),
        required_capabilities: required,
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::MillAllThenReturnEvenCreature,
                inputs: vec![chooser, amount],
                continuation_slot: Some(0),
                item_bound: crate::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

/// Receiver of a committed receipt must authenticate the full producer
/// program instead of treating any occurrence of the action as a match.
#[must_use]
pub fn decode(program: &Program) -> Option<u16> {
    let [Operation::ConstInt { value, .. }, ..] = program.operations.as_slice() else {
        return None;
    };
    let count = u16::try_from(*value).ok()?;
    (self::program(count).as_ref() == Some(program)).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticator_checks_work_bound_and_the_complete_program() {
        let exact = program(4).unwrap();
        let verified = crate::verify(&exact, &crate::NativeRegistry::default()).unwrap();
        assert_eq!(verified.continuation_count, 1);
        assert_eq!(decode(&exact), Some(4));
        assert!(program(0).is_none());
        assert!(program(crate::MAXIMUM_BOUNDED_ITEMS + 1).is_none());
        let mut incomplete = exact.clone();
        incomplete.operations.pop();
        assert_eq!(decode(&incomplete), None);
        let mut altered = exact;
        let Operation::ApplyAction { item_bound, .. } = &mut altered.operations[1] else {
            unreachable!()
        };
        *item_bound -= 1;
        assert_eq!(decode(&altered), None);
    }
}
