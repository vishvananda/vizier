//! Split the independent control and Role instructions at their typed envelope.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::Operation;

pub(super) fn is_composite(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Spell
        && ability.targets.len() == 2
        && ability.programs.continuous.len() == 2
        && super::misc_render::resolution_program(catalog, ability).is_ok_and(|program| {
            program.operations.len() >= 4
                && super::target_group_decode::scalar_program_in_group(
                    &vizier_rules::Program {
                        operations: program.operations[program.operations.len() - 4..].to_vec(),
                        ..program.clone()
                    },
                    2,
                    1,
                )
                .is_some()
        })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("temporary control and attached Role");
    let [control_target, role_target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell
        || control_target.minimum != 1
        || control_target.maximum != 1
        || role_target.minimum != 0
        || role_target.maximum != 1
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let split = program
        .operations
        .len()
        .checked_sub(4)
        .ok_or_else(invalid)?;
    let mut tail = program.clone();
    tail.operations = program.operations[split..].to_vec();
    let scalar =
        super::target_group_decode::scalar_program_in_group(&tail, 2, 1).ok_or_else(invalid)?;
    let mut primary = program.clone();
    primary.operations.truncate(split);
    primary.operations.push(Operation::Return);
    primary
        .parameters
        .retain(|parameter| parameter.value_type != vizier_rules::ValueType::Definition);
    let mut scratch = catalog.clone();
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    *scratch
        .programs
        .get_mut(usize::try_from(id.index()).map_err(|_| invalid())?)
        .ok_or_else(invalid)? = primary;
    let mut subject = ability.clone();
    subject.targets = vec![control_target.clone()];
    let mut output = super::temporary_control_render::render(&scratch, face, &subject)?;
    subject.targets = vec![role_target.clone()];
    output.push(RulesTextToken::Text("\n".to_owned()));
    output.extend(super::role_token_render::render_scalar(
        catalog, face, &subject, &scalar,
    )?);
    Ok(output)
}
