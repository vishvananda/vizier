//! Render the captured power and toughness from their shared amount producers.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, DurationKind, Operation, Program, Register, ValueType};

use super::super::{
    RulesTextErrorKind, RulesTextToken,
    fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, effect_recipient},
};
use super::{AmountTerm, CountBindings, decode_operand};

struct StatAmounts {
    amounts: Vec<(Register, AmountTerm)>,
    axes: [usize; 2],
}

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let StatAmounts { amounts, axes } = decode(catalog, program, ability).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        use super::super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
        if !matches!(
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
            SimpleTriggerContext::SourceEnters | SimpleTriggerContext::SourceAttacks
        ) {
            return Err(invalid());
        }
        output.text(", ");
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if ability.trigger.is_some() && ability.targets.is_empty() {
        output.text("it");
    } else {
        output.extend(effect_recipient(
            catalog,
            face,
            ability,
            ability.trigger.is_none(),
        )?);
    }
    output.text(" gets ");
    for (axis, index) in axes.into_iter().enumerate() {
        if axis != 0 {
            output.text("/");
        }
        let (sign, amount) = magnitude(&amounts[index].1);
        output.text(sign);
        if let AmountTerm::Constant(value) = amount {
            output.text(value.to_string());
        } else {
            output.text(if index == first_variable(&amounts) {
                "X"
            } else {
                "Y"
            });
        }
    }
    output.text(" until end of turn");
    let mut variables = 0;
    for (_, term) in &amounts {
        let (_, term) = magnitude(term);
        if !matches!(term, AmountTerm::Constant(_)) {
            output.text(if variables == 0 {
                ", where X is "
            } else {
                " and Y is "
            });
            term.append_total(&mut output, catalog);
            variables += 1;
        }
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn magnitude(term: &AmountTerm) -> (&'static str, &AmountTerm) {
    if let AmountTerm::Negated(magnitude) = term {
        ("-", magnitude)
    } else {
        ("+", term)
    }
}

fn first_variable(amounts: &[(Register, AmountTerm)]) -> usize {
    amounts
        .iter()
        .position(|(_, term)| !matches!(magnitude(term).1, AmountTerm::Constant(_)))
        .expect("a counted modifier contains a variable")
}

fn decode(
    catalog: &DefinitionCatalog,
    program: &Program,
    ability: &AbilityDefinition,
) -> Option<StatAmounts> {
    let (ability_parameter, inputs) = program.parameters.split_last()?;
    let mut operations = program.operations.as_slice();
    let (target, inputs) = match ability.targets.as_slice() {
        [] => (None, inputs),
        [_] => {
            let [target, rest @ ..] = inputs else {
                return None;
            };
            let [
                Operation::ValidateTarget {
                    target: bound,
                    target_spec: 1,
                },
                tail @ ..,
            ] = operations
            else {
                return None;
            };
            if *target != *bound || target.value_type != ValueType::Target {
                return None;
            }
            operations = tail;
            (Some(*target), rest)
        }
        _ => return None,
    };
    let (source, controller) = match inputs {
        [controller] if controller.value_type == ValueType::Player => (None, *controller),
        [source, controller]
            if source.value_type == ValueType::Object
                && controller.value_type == ValueType::Player =>
        {
            (Some(*source), *controller)
        }
        _ => return None,
    };
    let bindings = CountBindings {
        source,
        controller,
        target,
        receipts: &[],
    };
    let mut amounts = Vec::new();
    while !matches!(operations.first(), Some(Operation::Capture { .. })) {
        decode_operand(catalog, &mut operations, bindings, &mut amounts, true)?;
    }
    let [
        Operation::Capture {
            capture_tag: 0,
            value: recipient,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if Some(*recipient) != target.or(source)
        || inputs.as_slice() != [*ability_parameter, *duration]
        || ability_parameter.value_type != ValueType::Ability
        || ability.kind == AbilityKind::Static
        || !amounts.iter().any(|(_, value)| value.any_set(|_| true))
    {
        return None;
    }
    let index = |value| amounts.iter().position(|(register, _)| register == value);
    let axes = [index(power)?, index(toughness)?];
    (amounts.len() == if power == toughness { 1 } else { 2 })
        .then_some(StatAmounts { amounts, axes })
}

const fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("counted power and toughness modifier")
}
