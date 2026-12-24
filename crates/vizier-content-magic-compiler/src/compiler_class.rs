//! Oracle Class frames lower to ordinary abilities with a typed level gate.
use crate::{AbilitySpec, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower_effect(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::AdvanceClassLevel { level }] = spec.effects.as_slice() else {
        return None;
    };
    let source = Register::new(0, ValueType::Target);
    let value = Register::new(1, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CoreAction(ActionKind::AdvanceClassLevel),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ConstInt {
                out: value,
                value: i64::from(*level),
            },
            Operation::ApplyAction {
                kind: ActionKind::AdvanceClassLevel,
                inputs: vec![source, value],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_class_tests.rs"]
pub(crate) mod tests;
