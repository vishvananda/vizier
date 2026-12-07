//! Typed procedure for looking at one library card and offering its destinations.

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::PermanentType;

/// The disposition available when battlefield placement is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    Keep,
    MayBottom,
}

/// Look at the controller's top card and offer a matching battlefield placement.
#[must_use]
pub fn program(
    card_type: PermanentType,
    tapped: bool,
    fallback: Fallback,
    kind: ProgramKind,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let filter = Register::new(1, ValueType::Int);
    let entry = Register::new(2, ValueType::Bool);
    let mut operations = vec![
        Operation::ConstInt {
            out: filter,
            value: i64::from(card_type.runtime_bit()),
        },
        Operation::ConstBool {
            out: entry,
            value: tapped,
        },
    ];
    let mut inputs = vec![player, filter, entry];
    if fallback == Fallback::Keep {
        let may_bottom = Register::new(3, ValueType::Bool);
        operations.push(Operation::ConstBool {
            out: may_bottom,
            value: false,
        });
        inputs.push(may_bottom);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::ChooseInspectedLibraryTopPlacement,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ChooseInspectedLibraryTopPlacement),
        ]
        .into(),
        operations,
    }
}

#[must_use]
pub fn card_type_from_operand(operand: i64) -> Option<PermanentType> {
    PermanentType::ALL
        .into_iter()
        .find(|kind| i64::from(kind.runtime_bit()) == operand)
}

#[must_use]
pub fn decode(code: &Program) -> Option<(PermanentType, bool, Fallback)> {
    let [
        Operation::ConstInt { value: filter, .. },
        Operation::ConstBool { value: tapped, .. },
        ..,
    ] = code.operations.as_slice()
    else {
        return None;
    };
    let card_type = card_type_from_operand(*filter)?;
    let fallback = if matches!(
        code.operations.get(2),
        Some(Operation::ConstBool { value: false, .. })
    ) {
        Fallback::Keep
    } else {
        Fallback::MayBottom
    };
    (matches!(
        code.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && program(card_type, *tapped, fallback, code.kind) == *code)
        .then_some((card_type, *tapped, fallback))
}
