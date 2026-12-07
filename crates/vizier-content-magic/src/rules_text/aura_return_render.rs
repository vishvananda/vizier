use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, attached_subject,
};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render_attached_creature_return(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached creature return",
        ))?;
    if program != &crate::attached_owner_hand_return_program(false) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached owner-hand return",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Return ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" to its owner's hand.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_attached_creature_and_source_return(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached creature and source return",
        ))?;
    if program != &crate::attached_owner_hand_return_program(true) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached and source owner-hand return",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Return ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" and this Aura to their owners' hands.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
