//! Triggered permanent payments shared by spell-cast and upkeep templates.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn lower_counter_observed_spell(effect: &crate::EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        crate::EffectSpec::CounterTarget(crate::EffectRecipient::Target)
    ) {
        return None;
    }
    Some(counter_observed_spell())
}

pub(crate) fn counter_observed_spell() -> Program {
    let object = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CounterStackObject,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
