//! Render the validated fixed-or-recorded-color program, without Oracle text.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaSymbol};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed or recorded-color mana");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let fixed = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::chosen_color_mana_choice::decode)
        .ok_or_else(invalid)?;
    if !activation.is_mana_ability || activation.mana_kind_choices != crate::MANA_KINDS {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(fixed)));
    output.text(" or one mana of the chosen color.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
