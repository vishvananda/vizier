use vizier_rules::{ActionKind, DurationKind, Operation, Register, ValueType};

use super::{
    ProgramDecoder, RulesTextErrorKind, RulesTextToken, TokenBuilder, ability_activation_prefix,
    activation_suffix, append_power_toughness_modifier, decode_static_operation,
    resolution_program, target_phrase,
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let targets = &ability.targets;
    if targets.len() < 2 {
        return Err(invalid());
    }
    let [contribution_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    let contribution = catalog.program(*contribution_id).ok_or_else(invalid)?;
    if !matches!(
        decode_static_operation(contribution),
        Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    ) {
        return Err(invalid());
    }

    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let Some((source, target_registers)) = decoder.program.parameters.split_last() else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Ability
        || target_registers.len() != targets.len()
        || target_registers
            .iter()
            .any(|register| register.value_type != ValueType::Target)
        || !matches!(decoder.program.operations.last(), Some(Operation::Return))
    {
        return Err(invalid());
    }
    let blocks = &decoder.program.operations[..decoder.program.operations.len() - 1];
    let (chunks, remainder) = blocks.as_chunks::<8>();
    if !remainder.is_empty() || chunks.len() != targets.len() {
        return Err(invalid());
    }
    let mut modifiers = Vec::with_capacity(targets.len());
    for (index, (target, block)) in target_registers.iter().copied().zip(chunks).enumerate() {
        modifiers.push(decode_block(
            &decoder,
            block,
            target,
            *source,
            u32::try_from(index + 1).map_err(|_| invalid())?,
        )?);
    }

    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    for (index, ((power, toughness), target)) in modifiers.into_iter().zip(targets).enumerate() {
        if index != 0 {
            output.text("\n");
        }
        output.text("Target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(" gets ");
        append_power_toughness_modifier(&mut output, power, toughness);
        output.text(" until end of turn.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn decode_block(
    decoder: &ProgramDecoder<'_>,
    block: &[Operation],
    target: Register,
    source: Register,
    target_spec: u32,
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: spec,
        },
        Operation::ConstInt { out: power, .. },
        Operation::ConstInt { out: toughness, .. },
        Operation::Capture {
            capture_tag: 0,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: captured_toughness,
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
    ] = block
    else {
        return Err(invalid());
    };
    if *validated != target
        || *spec != target_spec
        || *captured_target != target
        || captured_power != power
        || captured_toughness != toughness
        || inputs.as_slice() != [source, *duration]
    {
        return Err(invalid());
    }
    Ok((decoder.number(*power)?, decoder.number(*toughness)?))
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("sequence of targeted pump actions")
}
