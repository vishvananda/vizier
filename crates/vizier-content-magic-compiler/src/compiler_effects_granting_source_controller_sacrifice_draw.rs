//! Lower an Aura granted sacrifice and draw ability using the granting Aura's controller.

use crate::{AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::SacrificeBoundObject,
        EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::GrantingSourceController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Activated {
        return None;
    }

    Some(program())
}

pub(crate) fn program() -> Program {
    let granting_source = Register::new(0, ValueType::Object);
    let granting_controller = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let sacrificed = Register::new(3, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![granting_source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::CoreAction(ActionKind::SacrificeObject),
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: granting_controller,
                kind: QueryKind::Controller,
                inputs: vec![granting_source],
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::AsTarget {
                out: sacrificed,
                input: granting_source,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![sacrificed],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![granting_controller, count],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use crate::{AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind, ValueType};

    pub(crate) fn granting_source_controller_is_read_before_the_grantor_is_sacrificed() {
        let spec = crate::AbilitySpec {
            kind: AbilityKind::Activated,
            active_zones: Vec::new(),
            activation: None,
            additional_costs: Vec::new(),
            target_count_cost_increase: None,
            variable_mana_requirement: None,
            variable_mana_life_gain_bound: None,
            variable_maximum: None,
            variable_definition: None,
            targets: Vec::new(),
            mode_choice: None,
            trigger: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
            resolution_objects: Vec::new(),
            resolution_mana_spend_restrictions: Vec::new(),
            effects: vec![
                EffectSpec::SacrificeBoundObject,
                EffectSpec::Primitive(EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::GrantingSourceController,
                }),
            ],
            duration: None,
        };
        let program = lower(&spec).expect("granted sacrifice and draw");
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|register| register.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Object]
        );
        assert_eq!(
            vizier_content_magic::granting_object_controller::parameter(&program),
            Some(program.parameters[0])
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::Controller,
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::AsTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                },
                Operation::Return,
            ]
        ));
    }
}
