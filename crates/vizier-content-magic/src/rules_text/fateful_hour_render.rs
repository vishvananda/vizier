//! Decode life guards and render their ordinary typed spell branches.
use super::{RulesTextErrorKind, RulesTextToken, decode::ProgramDecoder};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{IntegerComparison, Operation, Program, QueryKind};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("controller life branch")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let [
        Operation::Query {
            out: life,
            kind: QueryKind::PlayerLifeTotal,
            inputs,
        },
        Operation::ConstInt {
            out: limit,
            value: threshold,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::LessThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if inputs.len() != 1 || life != left || limit != right || holds != condition {
        return Err(invalid());
    }
    let labelled = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|m| m.external_id == "fateful_hour.spell");
    let prefix = if labelled { "Fateful hour — " } else { "" };
    let mut ordinary = ability.clone();
    ordinary.token_definitions.dedup();
    let ability = &ordinary;
    let mut copied = catalog.clone();
    if ability.token_definitions.len() == 1 {
        copied.programs[id.index() as usize] = branch(program, else_operations);
        let mut output = super::misc_render::render_token_creation(&copied, face, ability)?;
        copied.programs[id.index() as usize] = branch(program, then_operations);
        let count =
            ProgramDecoder::new(&copied.programs[id.index() as usize])?.create_token_count()?;
        let crate::ResolutionNumberExpression::Constant(count) = count else {
            return Err(invalid());
        };
        let count = match count {
            1 => "one".into(),
            2 => "two".into(),
            3 => "three".into(),
            4 => "four".into(),
            5 => "five".into(),
            n => n.to_string(),
        };
        output.push(RulesTextToken::Text(format!("\n{prefix}If you have {threshold} or less life, create {count} of those tokens instead.")));
        return Ok(output);
    }
    // Additive riders retain the ordinary prefix, then draw only in the true branch.
    let mut output = Vec::new();
    let enhanced_tail = if else_operations.is_empty() {
        then_operations.as_slice()
    } else {
        copied.programs[id.index() as usize] = branch(program, else_operations);
        output.extend(super::action_render::render_counter(
            &copied, face, ability,
        )?);
        output.push(RulesTextToken::Text("\n".into()));
        then_operations
            .get(then_operations.len().checked_sub(2).ok_or_else(invalid)?..)
            .ok_or_else(invalid)?
    };
    copied.programs[id.index() as usize] = branch(program, enhanced_tail);
    let mut draw = super::numeric_render::render_draw(&copied, face, ability, false)?;
    if let Some(RulesTextToken::Text(text)) = draw.first_mut() {
        text.get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase();
    }
    output.push(RulesTextToken::Text(format!(
        "{prefix}If you have {threshold} or less life, "
    )));
    output.extend(draw);
    Ok(output)
}
fn branch(program: &Program, operations: &[Operation]) -> Program {
    Program {
        operations: operations
            .iter()
            .cloned()
            .chain([Operation::Return])
            .collect(),
        ..program.clone()
    }
}
