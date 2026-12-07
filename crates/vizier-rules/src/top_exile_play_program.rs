//! Identify the timed and during-resolution modes of top-library play.

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopExilePlay<'a> {
    DuringResolution {
        count: u16,
    },
    Timed {
        count: u16,
        duration: &'a DurationKind,
    },
    FreerunningTimed {
        ordinary_count: u16,
        maximum: u16,
    },
}

#[must_use]
pub fn top_exile_play(program: &Program) -> Option<TopExilePlay<'_>> {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
    {
        return None;
    }
    if let Some((ordinary_count, maximum)) = freerunning_top_counts(program) {
        return Some(TopExilePlay::FreerunningTimed {
            ordinary_count,
            maximum,
        });
    }
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player {
        return None;
    }
    let [Operation::ConstInt { out: count, value }, operations @ ..] =
        program.operations.as_slice()
    else {
        return None;
    };
    let bound = u16::try_from(*value)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))?;
    let (duration, operation) = match operations {
        [action, Operation::Return] => (None, action),
        [
            Operation::ConstDuration { out, value },
            action,
            Operation::Return,
        ] => (Some((*out, value)), action),
        _ => return None,
    };
    let Operation::ApplyAction {
        kind: ActionKind::ExileTopForPlay,
        inputs,
        continuation_slot,
        item_bound,
    } = operation
    else {
        return None;
    };
    if *item_bound != bound || count.value_type != ValueType::Int {
        return None;
    }
    match (duration, continuation_slot) {
        (None, Some(0)) if inputs.as_slice() == [*player, *count] => {
            Some(TopExilePlay::DuringResolution { count: bound })
        }
        (Some((expiry, duration)), None)
            if expiry.value_type == ValueType::Duration
                && inputs.as_slice() == [*player, *count, expiry] =>
        {
            Some(TopExilePlay::Timed {
                count: bound,
                duration,
            })
        }
        _ => None,
    }
}

const NEXT_CLEANUP: DurationKind = DurationKind::UntilNextStep {
    player: crate::DurationPlayer::EffectController,
    step: crate::DurationStep::Cleanup,
};

fn freerunning_top_counts(program: &Program) -> Option<(u16, u16)> {
    if program.kind != ProgramKind::Resolution || !program.captures.is_empty() {
        return None;
    }
    let [player, paid, announced_x] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: ordinary,
            value,
        },
        Operation::ConstDuration {
            out: duration,
            value: expiration,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *expiration != NEXT_CLEANUP
        || condition != paid
        || player.value_type != ValueType::Player
        || paid.value_type != ValueType::Bool
        || announced_x.value_type != ValueType::Int
        || ordinary.value_type != ValueType::Int
        || duration.value_type != ValueType::Duration
        || [
            player.index,
            paid.index,
            announced_x.index,
            ordinary.index,
            duration.index,
        ] != [0, 1, 2, 3, 4]
    {
        return None;
    }
    let fixed = u16::try_from(*value)
        .ok()
        .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))?;
    let check = |ops: &[Operation], count| match ops {
        [
            Operation::ApplyAction {
                kind: ActionKind::ExileTopForPlay,
                inputs,
                continuation_slot: None,
                item_bound,
            },
        ] if inputs.as_slice() == [*player, count, *duration] => Some(*item_bound),
        _ => None,
    };
    let maximum = check(then_operations, *announced_x)?;
    (maximum == MAXIMUM_BOUNDED_ITEMS && check(else_operations, *ordinary)? == fixed)
        .then_some((fixed, maximum))
}

/// The paid alternative's register and announced X are bound by the exact
/// resolving spell. The same bounded timed exile action consumes either count.
#[must_use]
pub fn freerunning_top_exile_program(ordinary_count: u16) -> Option<Program> {
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&ordinary_count) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let paid = Register::new(1, ValueType::Bool);
    let announced_x = Register::new(2, ValueType::Int);
    let ordinary = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    let kind = ActionKind::ExileTopForPlay;
    let action = |count, item_bound| Operation::ApplyAction {
        kind,
        inputs: vec![player, count, duration],
        continuation_slot: None,
        item_bound,
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, paid, announced_x],
        captures: Vec::new(),
        required_capabilities: kind
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(kind)])
            .collect(),
        operations: vec![
            Operation::ConstInt {
                out: ordinary,
                value: i64::from(ordinary_count),
            },
            Operation::ConstDuration {
                out: duration,
                value: NEXT_CLEANUP,
            },
            Operation::If {
                condition: paid,
                then_operations: vec![action(announced_x, MAXIMUM_BOUNDED_ITEMS)],
                else_operations: vec![action(ordinary, ordinary_count)],
            },
            Operation::Return,
        ],
    })
}

/// The source incarnation is read from the checked stack ability. The only
/// operand is its controller, whose own top card can acquire the grant.
#[must_use]
pub fn top_exile_grant_program(kind: ProgramKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::RegisterTopExilePlayGrant),
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::RegisterTopExilePlayGrant,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_top_exile_grant(program: &Program) -> bool {
    matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && program.captures.is_empty()
        && matches!(program.parameters.as_slice(), [player] if player.value_type == ValueType::Player
            && matches!(program.operations.as_slice(), [
                Operation::ApplyAction {
                    kind: ActionKind::RegisterTopExilePlayGrant,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*player]))
}

#[cfg(test)]
mod freerunning_tests {
    use super::*;

    #[test]
    fn paid_branch_and_ordinary_branch_share_one_typed_deadline_and_action() {
        let program = freerunning_top_exile_program(2).unwrap();
        crate::verify(&program, &crate::NativeRegistry::default()).unwrap();
        assert_eq!(
            top_exile_play(&program),
            Some(TopExilePlay::FreerunningTimed {
                ordinary_count: 2,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            })
        );
        let mut wrong = program.clone();
        let Operation::If {
            then_operations, ..
        } = &mut wrong.operations[2]
        else {
            unreachable!()
        };
        let Operation::ApplyAction { inputs, .. } = &mut then_operations[0] else {
            unreachable!()
        };
        inputs[1] = Register::new(3, ValueType::Int);
        assert_eq!(top_exile_play(&wrong), None);
        assert_eq!(freerunning_top_exile_program(0), None);
    }
}
