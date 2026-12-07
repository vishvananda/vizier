//! Lower the optional private nonland discard through its typed action owner.

use std::collections::BTreeSet;

use crate::AbilityKind;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower(kind: AbilityKind) -> Option<Program> {
    let program_kind = match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let player = Register::new(0, ValueType::Player);
    let chooser = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![player, chooser],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
            Capability::CoreAction(ActionKind::TargetHandOptionalNonlandDiscardByChooser),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::TargetHandOptionalNonlandDiscardByChooser,
                inputs: vec![player, chooser, count],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
