//! Render two independent target-counter effects from one spell resolution.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, CounterKind, DefinitionCatalog};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, effect_recipient};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.targets.len() != 2
        || ability.targets[0].minimum != 1
        || ability.targets[0].maximum != 1
        || ability.targets[1].minimum != 1
        || ability.targets[1].maximum != 1
        || ability.targets[0].predicate != ability.targets[1].predicate
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two independent target-counter groups",
        ));
    }

    let program = resolution_program(catalog, ability)?;
    let [first_target, second_target] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two target-counter parameters",
        ));
    };
    if first_target.value_type != ValueType::Target
        || second_target.value_type != ValueType::Target
        || program.kind != ProgramKind::Resolution
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two typed target-counter parameters",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated_first,
            target_spec: 1,
        },
        Operation::ValidateTarget {
            target: validated_second,
            target_spec: 2,
        },
        Operation::ConstInt {
            out: counter_register,
            ..
        },
        Operation::ConstInt {
            out: amount_register,
            ..
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: first_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: second_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two target-counter proposals",
        ));
    };
    if validated_first != first_target
        || validated_second != second_target
        || first_inputs.as_slice() != [*first_target, *counter_register, *amount_register]
        || second_inputs.as_slice() != [*second_target, *counter_register, *amount_register]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two target-counter operands",
        ));
    }

    let decoder = ProgramDecoder::new(program)?;
    let counter = CounterKind::from_runtime_tag(decoder.integer(*counter_register)?).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered counter kind"),
    )?;
    if decoder.integer(*amount_register)? != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one counter for each target",
        ));
    }

    let mut output = TokenBuilder::default();
    for index in 0..2 {
        if index != 0 {
            output.text("\n");
        }
        output.text("Put a ");
        output.token(RulesTextToken::Counter(counter));
        output.text(" on ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(".");
    }
    Ok(output.finish())
}
