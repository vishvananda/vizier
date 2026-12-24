//! Canonical bounded program for independently chosen, simultaneous hand discards.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

/// Players whose hands participate in one simultaneous discard (101.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardGroup {
    Opponents,
    All,
}

#[must_use]
pub fn opponent_discard_program(count: i64) -> Program {
    group_discard_program(
        ProgramKind::TriggerResolution,
        DiscardGroup::Opponents,
        count,
    )
}

/// Each player chooses privately before any selected cards move.
#[must_use]
pub fn group_discard_program(kind: ProgramKind, group: DiscardGroup, count: i64) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let players = Register::new(2, ValueType::PlayerSet);
    let player = Register::new(3, ValueType::Player);
    let opponent = Register::new(4, ValueType::Bool);
    let discard = Operation::ApplyAction {
        kind: ActionKind::TargetHandDiscardByChooser,
        inputs: vec![player, player, amount],
        continuation_slot: Some(0),
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    };
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::DiscardProposal,
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
    ]);
    if group == DiscardGroup::Opponents {
        required_capabilities.insert(Capability::StateQuery);
    }
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![controller],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities,
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: controller,
            },
            Operation::ConstInt {
                out: amount,
                value: count,
            },
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: match group {
                    DiscardGroup::All => vec![discard],
                    DiscardGroup::Opponents => vec![
                        Operation::Query {
                            out: opponent,
                            kind: QueryKind::PlayersAreOpponents,
                            inputs: vec![controller, player],
                        },
                        Operation::If {
                            condition: opponent,
                            then_operations: vec![discard],
                            else_operations: Vec::new(),
                        },
                    ],
                },
            },
            Operation::Return,
        ],
    }
}

/// The group planner owns only this complete procedure. Identify the
/// recipient set from the loop, then check every operand and capability.
#[must_use]
pub fn decode_group_discard(program: &Program) -> Option<(DiscardGroup, i64)> {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return None;
    }
    let [
        Operation::Capture { .. },
        Operation::ConstInt { value, .. },
        Operation::Select {
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        },
        Operation::ForEach { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let group = match operations.as_slice() {
        [
            Operation::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser,
                ..
            },
        ] => DiscardGroup::All,
        [
            Operation::Query {
                kind: QueryKind::PlayersAreOpponents,
                ..
            },
            Operation::If { .. },
        ] => DiscardGroup::Opponents,
        _ => return None,
    };
    (*value > 0 && *program == group_discard_program(program.kind, group, *value))
        .then_some((group, *value))
}

#[must_use]
pub fn decode_opponent_discard(program: &Program) -> Option<i64> {
    match (program.kind, decode_group_discard(program)?) {
        (ProgramKind::TriggerResolution, (DiscardGroup::Opponents, n)) => Some(n),
        _ => None,
    }
}

#[test]
fn simultaneous_discard_checks_the_chooser_filter_count_and_complete_body() {
    for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
        for group in [DiscardGroup::All, DiscardGroup::Opponents] {
            let program = group_discard_program(kind, group, 2);
            assert_eq!(decode_group_discard(&program), Some((group, 2)));
            assert_eq!(
                program
                    .required_capabilities
                    .contains(&Capability::StateQuery),
                group == DiscardGroup::Opponents
            );
            assert!(decode_group_discard(&group_discard_program(kind, group, 0)).is_none());
            let mut tail = program.clone();
            tail.operations.push(Operation::Return);
            assert!(decode_group_discard(&tail).is_none());
            let mut wrong = program;
            let Operation::ForEach { operations, .. } = &mut wrong.operations[3] else {
                unreachable!()
            };
            let action = match operations.as_mut_slice() {
                [discard] => discard,
                [
                    _,
                    Operation::If {
                        then_operations, ..
                    },
                ] => &mut then_operations[0],
                _ => unreachable!(),
            };
            let Operation::ApplyAction { inputs, .. } = action else {
                unreachable!()
            };
            inputs[1] = wrong.parameters[0];
            assert!(decode_group_discard(&wrong).is_none());
        }
    }
}
