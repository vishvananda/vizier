//! Split the independent damage and Role target groups at their typed envelope.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("damage then attached Role");
    if ability.kind != AbilityKind::Spell || ability.targets.len() != 2 {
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
        super::target_group_decode::scalar_program_in_group(&tail, 2, ability.targets[1].maximum)
            .ok_or_else(invalid)?;
    let mut primary = program.clone();
    primary.operations.truncate(split);
    primary.operations.push(Operation::Return);
    let mut scratch = catalog.clone();
    let program_id = ability.programs.resolution.ok_or_else(invalid)?;
    scratch.programs[usize::try_from(program_id.index()).map_err(|_| invalid())?] = primary;
    let mut subject = ability.clone();
    subject.targets = vec![ability.targets[0].clone()];
    let mut output = super::numeric_render::render_damage(&scratch, face, &subject)?;
    subject.targets = vec![ability.targets[1].clone()];
    output.push(RulesTextToken::Text("\n".to_owned()));
    output.extend(super::role_token_render::render_scalar(
        catalog, face, &subject, &scalar,
    )?);
    Ok(output)
}
