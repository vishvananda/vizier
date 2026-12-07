//! Typed resolution for a creature's requirement to attack a specified player.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let creature = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![creature, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::RequireAttackAtPlayer),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: creature,
                target_spec: 1,
            },
            Operation::ValidateTarget {
                target: player,
                target_spec: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::RequireAttackAtPlayer,
                inputs: vec![creature, player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Require the resolving trigger's source to attack a sampled opponent this combat.
#[must_use]
pub fn random_opponent_program() -> Program {
    let kind = ActionKind::RequireSourceAttackAtRandomOpponent;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(kind)]),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
