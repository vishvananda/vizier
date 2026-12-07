//! Render an activated copy token with its linked end-step exile.
use super::super::{RulesTextErrorKind, RulesTextToken};
use super::TokenBuilder;
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, GrantedKeyword};
use vizier_rules::{ProgramKind, ScheduleBoundaryKind, ScheduleStep};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = |shape| RulesTextErrorKind::InvalidProgramShape(shape);
    let activation = ability
        .activation
        .as_ref()
        .ok_or_else(|| invalid("activated copy token activation"))?;
    if ability.kind != AbilityKind::Activated {
        return Err(invalid("activated copy token ability kind"));
    }
    if ability.trigger.is_some() {
        return Err(invalid("activated copy token trigger"));
    }
    if !ability.targets.is_empty() {
        return Err(invalid("activated copy token targets"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(|| invalid("registered activated copy token program"))?;
    let [vizier_rules::Operation::ConstInt { value: tag, .. }, ..] = program.operations.as_slice()
    else {
        return Err(invalid("activated copy token keyword"));
    };
    let keyword = GrantedKeyword::from_runtime_tag(*tag)
        .ok_or_else(|| invalid("activated copy token keyword"))?;
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    if *program
        != crate::token_copy_program::program(
            keyword.runtime_tag(),
            false,
            boundary,
            ProgramKind::Resolution,
        )
    {
        return Err(invalid("typed activated copy token program"));
    }
    let (payload, _) =
        super::super::schedule_payload::linked_payload(catalog, ability, Some(boundary))
            .ok_or_else(|| invalid("linked next end-step exile payload"))?;
    if !matches!(
        payload.action,
        super::super::schedule_payload::PayloadAction::Exile
    ) {
        return Err(invalid("next end-step exile action"));
    }

    let mut output = TokenBuilder::default();
    output.extend(super::super::fragments::ability_activation_prefix(
        catalog, face, ability,
    )?);
    output.text(format!("Create a token that's a copy of this creature, except it has {}. Exile that token at the beginning of the next end step.", keyword.oracle_name().to_lowercase()));
    output.extend(super::super::fragments::activation_suffix(
        catalog, face, activation,
    ));
    Ok(output.finish())
}

/// Render only the exact source-bound, unmodified one-token program.
pub(super) fn render_plain_source_copy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("activated plain source copy");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.token_definitions.len() != 1
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if *program != crate::token_copy_program::plain_source_copy() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(super::super::fragments::ability_activation_prefix(
        catalog, face, ability,
    )?);
    output.text("Create a token that's a copy of this creature.");
    output.extend(super::super::fragments::activation_suffix(
        catalog, face, activation,
    ));
    Ok(output.finish())
}
