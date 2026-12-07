//! Canonical bounded program for independently chosen, simultaneous hand discards.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

/// Build the source-controller-bound opponent hand-discard program.
#[must_use]
pub fn opponent_discard_program(count: i64) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let players = Register::new(2, ValueType::PlayerSet);
    let player = Register::new(3, ValueType::Player);
    let opponent = Register::new(4, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DiscardProposal,
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::TargetHandDiscardByChooser),
        ]),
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
                operations: vec![
                    Operation::Query {
                        out: opponent,
                        kind: QueryKind::PlayersAreOpponents,
                        inputs: vec![controller, player],
                    },
                    Operation::If {
                        condition: opponent,
                        then_operations: vec![Operation::ApplyAction {
                            kind: ActionKind::TargetHandDiscardByChooser,
                            inputs: vec![player, player, amount],
                            continuation_slot: Some(0),
                            item_bound: MAXIMUM_BOUNDED_ITEMS,
                        }],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

/// Admit every operand of this whole-batch procedure before it reaches its planner.
#[must_use]
pub fn decode_opponent_discard(program: &Program) -> Option<i64> {
    let Operation::ConstInt { value: count, .. } = program.operations.get(1)? else {
        return None;
    };
    (*count > 0 && *program == opponent_discard_program(*count)).then_some(*count)
}
