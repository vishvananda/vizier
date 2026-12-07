//! A source-power quantity uses the same counter proposal as fixed placement.
use crate::{AbilitySpec, CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::SourcePower,
            recipient: EffectRecipient::Target,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Object);
    let kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let positive = Register::new(5, ValueType::Bool);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: positive,
                left: amount,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            // A negative power means no counters, never a counter-removal instruction.
            Operation::If {
                condition: positive,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![target, kind, amount],
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}
