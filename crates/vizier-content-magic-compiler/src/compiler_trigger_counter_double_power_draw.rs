//! Resolve doubling a source's counters before checking its resulting power.

use crate::{
    AbilityKind, AbilitySpec, CounterChangeAmount, CounterKind, EffectCondition, EffectPrimitive,
    EffectRecipient, EffectSpec,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(CounterKind::PlusOnePlusOne),
            amount: CounterChangeAmount::SourceCount,
            recipient: EffectRecipient::Source,
        }),
        EffectSpec::Conditional {
            condition: EffectCondition::SourcePowerAtLeast(minimum),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || spec.trigger.is_none()
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || !matches!(
            effect.as_ref(),
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })
        )
    {
        return None;
    }
    Some(program(*minimum))
}

fn program(minimum: i64) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let source_object = Register::new(1, ValueType::Object);
    let source = Register::new(2, ValueType::Target);
    let counter_kind = Register::new(3, ValueType::Int);
    let current_count = Register::new(4, ValueType::Int);
    let power = Register::new(5, ValueType::Int);
    let threshold = Register::new(6, ValueType::Int);
    let holds = Register::new(7, ValueType::Bool);
    let one = Register::new(8, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, source_object],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CounterChangeProposal,
            Capability::DrawProposal,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source_object,
            },
            Operation::AsTarget {
                out: source,
                input: source_object,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::Query {
                out: current_count,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![source_object, counter_kind],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, current_count],
            },
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![source_object],
            },
            Operation::ConstInt {
                out: threshold,
                value: minimum,
            },
            Operation::CompareInt {
                out: holds,
                left: power,
                right: threshold,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![
                    Operation::ConstInt { out: one, value: 1 },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![controller, one],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{Operation, ProposalKind, QueryKind};

    pub(crate) fn doubles_counter_total_before_testing_power_and_drawing(
        card: &crate::CompiledCard,
    ) {
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                matches!(
                    ability.spec.effects.first(),
                    Some(crate::EffectSpec::Primitive(
                        crate::EffectPrimitive::ChangeObjectCounters {
                            amount: crate::CounterChangeAmount::SourceCount,
                            ..
                        }
                    ))
                )
            })
            .expect("double-counter attack trigger");
        let program = &ability.program;
        let counter_change = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        ..
                    }
                )
            })
            .expect("counter change");
        let power_query = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectPower,
                        ..
                    }
                )
            })
            .expect("resulting power query");
        let draw = program
            .operations
            .iter()
            .position(|operation| matches!(operation, Operation::If { then_operations, .. } if then_operations.iter().any(|nested| matches!(nested, Operation::ProposeEvent { kind: ProposalKind::Draw, .. }))))
            .expect("conditional draw");
        assert!(counter_change < power_query && power_query < draw);
    }
}
