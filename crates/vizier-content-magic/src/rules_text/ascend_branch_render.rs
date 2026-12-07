//! Render conditional spell effects from their typed blessing query and branches.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, Program, ProgramKind, QueryKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("city's blessing spell branch")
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
            out,
            kind: QueryKind::PlayerHasCitysBlessing,
            inputs,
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
    if program.kind != ProgramKind::Resolution
        || !ability.targets.is_empty()
        || inputs.len() != 1
        || inputs[0].value_type != ValueType::Player
        || !program.parameters.contains(&inputs[0])
        || out != condition
    {
        return Err(invalid());
    }
    let mut copied = catalog.clone();
    copied.programs[id.index() as usize] = branch(program, else_operations);
    let pump = !ability.programs.continuous.is_empty();
    let mut tokens = ordinary(&copied, face, ability, pump)?;
    copied.programs[id.index() as usize] = branch(program, then_operations);
    let mut enhanced = ordinary(&copied, face, ability, pump)?;
    let Some(RulesTextToken::Text(first)) = enhanced.first_mut() else {
        return Err(invalid());
    };
    let (prefix, replacement) = if pump {
        (
            "Creatures you control get ",
            "If you have the city's blessing, those creatures get ",
        )
    } else {
        ("Draw ", "If you have the city's blessing, draw ")
    };
    *first = first
        .strip_prefix(prefix)
        .map(|rest| format!("{replacement}{rest}"))
        .ok_or_else(invalid)?;
    let Some(RulesTextToken::Text(last)) = enhanced.last_mut() else {
        return Err(invalid());
    };
    let Some(stem) = last.strip_suffix('.') else {
        return Err(invalid());
    };
    *last = format!("{stem} instead.");
    tokens.push(RulesTextToken::Text(" ".into()));
    tokens.extend(enhanced);
    Ok(tokens)
}

fn ordinary(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    pump: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if pump {
        super::action_render::render_object_set_pump(catalog, face, ability)
    } else {
        super::numeric_render::render_draw(catalog, face, ability, false)
    }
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
