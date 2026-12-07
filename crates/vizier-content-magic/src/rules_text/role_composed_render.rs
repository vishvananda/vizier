//! Decode the temporary change preceding attached-token creation.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, append_power_toughness_modifier, target_phrase};
use super::token::RulesTextErrorKind;
use crate::{AbilityDefinition, DefinitionCatalog, StaticOperation, decode_static_operation};
use vizier_rules::{ActionKind, DurationKind};

pub(super) fn prefix(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    if decoder
        .unique_action(ActionKind::CreateContinuousEffect)
        .is_err()
    {
        return Ok(false);
    }
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attached-token target group",
        ));
    };
    let [id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one temporary contribution",
        ));
    };
    let program = catalog
        .program(*id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered temporary contribution",
        ))?;
    match decode_static_operation(program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("temporary contribution"))?
    {
        StaticOperation::ModifyCapturedPowerToughness {
            power_capture,
            toughness_capture,
            ..
        } => {
            output.text("Target ");
            output.extend(target_phrase(catalog, target)?);
            output.text(" gets ");
            append_power_toughness_modifier(
                output,
                decoder.captured_number(power_capture)?,
                decoder.captured_number(toughness_capture)?,
            );
        }
        StaticOperation::GrantCapturedKeyword {
            keyword_capture, ..
        } => {
            output.text("One or two target creatures each gain ");
            output.text(
                decoder
                    .captured_keyword(keyword_capture)?
                    .oracle_name()
                    .to_lowercase(),
            );
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "temporary attached-token prefix",
            ));
        }
    }
    output.text(" until end of turn. ");
    if target.maximum > 1 {
        output.text("For each of those creatures, create a ");
    } else {
        output.text("Create a ");
    }
    Ok(true)
}

pub(super) fn element_program(program: &vizier_rules::Program) -> Option<vizier_rules::Program> {
    let [
        vizier_rules::Operation::Select {
            out,
            selector: vizier_rules::SelectorKind::LegalTargets,
            inputs,
            maximum,
        },
        vizier_rules::Operation::ForEach {
            collection,
            item,
            maximum: bound,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations,
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if out != collection || maximum != bound || inputs.len() != 1 {
        return None;
    }
    let mut element = program.clone();
    element.parameters.insert(0, *item);
    element.operations.clone_from(operations);
    element.operations.push(vizier_rules::Operation::Return);
    Some(element)
}
