//! Decoding of the `EmitDamageRule` contribution: a static rule that changes
//! damage before it is dealt (rules 614.1a and 615.1).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{DamageRule, Operation, Program, ValueType};

use crate::{StaticRestriction, StaticRestrictionError};

/// What one input of a static rule's predicate names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamageRuleInput {
    /// The controller of the rule's source.
    Controller,
    /// The rule's source.
    Source,
    /// A subtype word.
    Subtype(String),
}

pub type StaticDamageRule = DamageRule<DamageRuleInput>;

/// The static damage rule that a program states. `None` is a program without
/// this operation. An error is a malformed program with it.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        constants @ ..,
        Operation::EmitDamageRule { rule },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    Some(
        decode(program, constants, rule)
            .map(|rule| StaticRestriction::DamageRule(Box::new(rule)))
            .ok_or(StaticRestrictionError),
    )
}

/// What each register of the program binds: every constant is a subtype word
/// and every parameter is the controller or the source, each once.
pub(crate) fn bound_inputs(
    program: &Program,
    constants: &[Operation],
) -> Option<Vec<(vizier_rules::Register, DamageRuleInput)>> {
    let mut bound = Vec::with_capacity(program.parameters.len() + constants.len());
    for parameter in &program.parameters {
        let input = if parameter.value_type == ValueType::Player {
            DamageRuleInput::Controller
        } else if parameter.value_type == ValueType::Object {
            DamageRuleInput::Source
        } else {
            return None;
        };
        if bound.iter().any(|(_, previous)| *previous == input) {
            return None;
        }
        bound.push((*parameter, input));
    }
    for constant in constants {
        let Operation::ConstSubtype { out, value } = constant else {
            return None;
        };
        if out.value_type != ValueType::Subtype || value.is_empty() {
            return None;
        }
        bound.push((*out, DamageRuleInput::Subtype(value.clone())));
    }
    Some(bound)
}

/// Each register that the program binds is read.
fn decode(
    program: &Program,
    constants: &[Operation],
    rule: &DamageRule<vizier_rules::Register>,
) -> Option<StaticDamageRule> {
    if !rule.is_valid() {
        return None;
    }
    let bound = bound_inputs(program, constants)?;
    if bound
        .iter()
        .any(|(register, _)| !rule.inputs().any(|input| input == register))
    {
        return None;
    }
    rule.try_map(|input| {
        bound
            .iter()
            .find(|(register, _)| register == input)
            .map(|(_, value)| value.clone())
    })
}
