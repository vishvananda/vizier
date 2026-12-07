//! Power-based resource production uses the shared resource effect and ordinary query/action.
use crate::{EffectPrimitive, EffectSpec, ResolutionNumberExpression};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

pub(crate) fn source_power_mana(color: crate::ManaColor) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::ProduceResources {
        choices: vec![vec![color]],
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(ResolutionNumberExpression::SourcePower),
        validation: false,
    })
}

pub(super) fn lower(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(EffectPrimitive::ProduceResources {
        choices,
        recipient: crate::ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(ResolutionNumberExpression::SourcePower),
        validation: false,
    }) = effect
    else {
        return None;
    };
    let [choice] = choices.as_slice() else {
        return None;
    };
    let [color] = choice.as_slice() else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let amount = Register::new(2, ValueType::Int);
    let resource = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let positive = Register::new(5, ValueType::Bool);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: resource,
                value: *color as i64,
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
            Operation::If {
                condition: positive,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs: vec![player, resource, amount],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}
