//! A recorded color is an output of the source, never an activation choice.

use crate::{AbilityAst, ManaColor};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

pub(crate) fn produce(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_ability = true;
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ProduceResources {
                    choices: Vec::new(),
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: Some(crate::ManaKindSource::ChosenColor),
                    dynamic_count: None,
                    validation: false,
                },
            )],
            None,
        ),
        "activated.add_chosen_color_mana",
        "mana.add_chosen_color",
    )
}

pub(crate) fn lower() -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let color = Register::new(2, ValueType::Int);
    let absent = Register::new(3, ValueType::Int);
    let chosen = Register::new(4, ValueType::Bool);
    let amount = Register::new(5, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: color,
                kind: QueryKind::ObjectChosenColor,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: absent,
                value: ManaColor::Colorless as i64,
            },
            Operation::CompareInt {
                out: chosen,
                left: color,
                right: absent,
                comparison: IntegerComparison::NotEqual,
            },
            Operation::If {
                condition: chosen,
                then_operations: vec![
                    Operation::ConstInt {
                        out: amount,
                        value: 1,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        inputs: vec![player, color, amount],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_mana_chosen_color_tests.rs"]
pub(crate) mod tests;
