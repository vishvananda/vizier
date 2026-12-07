use vizier_rules::{Capability, Operation, Program, ProposalKind, Register, ValueType};

use crate::ability_spec::activated_effects;
use crate::{AbilityAst, EffectSpec};

pub(crate) fn counter_color_activation(
    mut activation: crate::ActivationSpec,
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    activation.variable_mana_cost_counter = Some(counter);
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![
                EffectSpec::ChangeSourceCounters {
                    counter,
                    amount: crate::ResolutionNumberExpression::Constant(1),
                    maximum: None,
                },
                EffectSpec::ScalarValueChoice(crate::compiler_value_choice::source_color()),
            ],
            None,
        ),
        "activated.sleight_counter_color_choice",
        "counter.sleight_color_choice",
    )
}

pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(amount),
            maximum: None,
        },
        EffectSpec::ScalarValueChoice(choice),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if *choice != crate::compiler_value_choice::source_color() {
        return None;
    }
    let mut program = crate::compiler_value_choice::lower(choice)?;
    let source = program.parameters[0];
    let counter_register = Register::new(10, ValueType::Int);
    let amount_register = Register::new(11, ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::CounterChangeProposal);
    program.operations.splice(
        0..0,
        [
            Operation::ConstInt {
                out: counter_register,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount_register,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_register, amount_register],
            },
        ],
    );
    Some(program)
}
