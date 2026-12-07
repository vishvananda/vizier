//! The canonical typed shape for an instruction that blights one controlled creature.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlightDefinition {
    pub amount: u16,
    pub draw: Option<i64>,
}

#[must_use]
pub fn decode_blight(program: &Program) -> Option<BlightDefinition> {
    let [Operation::ConstInt { value, .. }, tail @ ..] = program.operations.as_slice() else {
        return None;
    };
    let amount = u16::try_from(*value).ok()?;
    let draw = match tail {
        [
            Operation::ApplyAction {
                kind: ActionKind::PerformBlight,
                ..
            },
            Operation::Return,
        ] => None,
        [
            Operation::ConstInt { value, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::PerformBlight,
                ..
            },
            Operation::Return,
        ] => Some(*value),
        _ => return None,
    };
    (blight_program(amount, program.kind, draw).as_ref() == Some(program))
        .then_some(BlightDefinition { amount, draw })
}

#[must_use]
pub fn blight_program(amount: u16, kind: ProgramKind, draw: Option<i64>) -> Option<Program> {
    if amount == 0
        || draw.is_some_and(|count| count <= 0)
        || !matches!(
            kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
    {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let drawn = Register::new(2, ValueType::Int);
    let mut operations = vec![Operation::ConstInt {
        out: count,
        value: i64::from(amount),
    }];
    let mut required_capabilities = std::collections::BTreeSet::from([
        Capability::PlayerDecision,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::PerformBlight),
    ]);
    if let Some(draw) = draw {
        operations.extend([
            Operation::ConstInt {
                out: drawn,
                value: draw,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, drawn],
            },
        ]);
        required_capabilities.insert(Capability::DrawProposal);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::PerformBlight,
            inputs: vec![player, count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn blight_decoder_requires_the_complete_canonical_instruction() {
        for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
            for amount in [1, 2, u16::MAX] {
                for draw in [None, Some(1), Some(3)] {
                    let program = blight_program(amount, kind, draw).unwrap();
                    assert_eq!(
                        decode_blight(&program),
                        Some(BlightDefinition { amount, draw })
                    );
                    let mut forged = program.clone();
                    forged.parameters.push(Register::new(3, ValueType::Player));
                    assert!(decode_blight(&forged).is_none());
                    let mut forged = program.clone();
                    forged.required_capabilities.clear();
                    assert!(decode_blight(&forged).is_none());
                    let mut forged = program;
                    let Operation::ApplyAction { inputs, .. } = forged
                        .operations
                        .iter_mut()
                        .find(|op| matches!(op, Operation::ApplyAction { .. }))
                        .unwrap()
                    else {
                        unreachable!();
                    };
                    inputs.reverse();
                    assert!(decode_blight(&forged).is_none());
                }
            }
        }
        assert!(blight_program(0, ProgramKind::Resolution, None).is_none());
        assert!(blight_program(1, ProgramKind::Resolution, Some(0)).is_none());
    }
}
