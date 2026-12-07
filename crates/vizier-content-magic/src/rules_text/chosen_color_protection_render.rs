use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("chosen color protection grant");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    if *resolution != crate::chosen_color_protection::resolution()
        || catalog.program(*contribution) != Some(&crate::chosen_color_protection::contribution())
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" gains protection from the chosen color until end of turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
