use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectSpec};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::TargetHasColor(color),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(
        effect.as_ref(),
        EffectSpec::CounterTarget(crate::EffectRecipient::Target)
    ) {
        return None;
    }
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if !matches!(
        target_spec.predicate,
        crate::TargetSpecPredicate::SpellCardTypes(_)
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let mask = Register::new(1, ValueType::Int);
    let matches = Register::new(2, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CounterStackObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(color.runtime_bit()),
            },
            Operation::Query {
                out: matches,
                kind: QueryKind::TargetHasColors,
                inputs: vec![target, mask],
            },
            Operation::If {
                condition: matches,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::CounterStackObject,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}
