//! Canonical program for a public library split with hand and graveyard destinations.
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType, library_pile_action,
};

const CONTROLLER: Register = Register::new(0, ValueType::Player);
const AMOUNT: Register = Register::new(1, ValueType::Int);
const ROLE: Register = Register::new(2, ValueType::Bool);
const ACTION: ActionKind = ActionKind::PublicLibraryPileChoice;

#[must_use]
pub fn program(kind: ProgramKind, count: u16, opponent_separates: bool) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![CONTROLLER],
        captures: Vec::new(),
        required_capabilities: ACTION
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(ACTION)])
            .collect(),
        operations: vec![
            Operation::ConstInt {
                out: AMOUNT,
                value: i64::from(count),
            },
            Operation::ConstBool {
                out: ROLE,
                value: opponent_separates,
            },
            Operation::ApplyAction {
                kind: ACTION,
                inputs: vec![CONTROLLER, AMOUNT, ROLE],
                continuation_slot: Some(0),
                item_bound: count,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode(value: &Program) -> Option<(u16, bool)> {
    let [
        Operation::ConstInt {
            out: AMOUNT,
            value: count,
        },
        Operation::ConstBool {
            out: ROLE,
            value: opponent_separates,
        },
        Operation::ApplyAction {
            kind: ACTION,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = value.operations.as_slice()
    else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    let required = ACTION.contract().required_capabilities;
    (matches!(
        value.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && value.version == IR_VERSION
        && value.continuation_version == CONTINUATION_VERSION
        && value.parameters == [CONTROLLER]
        && value.captures.is_empty()
        && value.required_capabilities.len() == required.len() + 1
        && value
            .required_capabilities
            .contains(&Capability::CoreAction(ACTION))
        && required
            .iter()
            .all(|capability| value.required_capabilities.contains(capability))
        && inputs == &[CONTROLLER, AMOUNT, ROLE]
        && count == *item_bound
        && (1..=library_pile_action::MAX_CARDS).contains(&count))
    .then_some((count, *opponent_separates))
}
