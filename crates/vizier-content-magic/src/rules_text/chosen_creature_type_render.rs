use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::RulesTextErrorKind;
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("chosen creature-type replacement");
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    let contributions: Vec<_> = ability
        .programs
        .continuous
        .iter()
        .map(|id| catalog.program(*id))
        .collect();
    let source_type_choice = resolution == Some(&crate::chosen_creature_type::resolution())
        && contributions == [Some(&crate::chosen_creature_type::contribution())];
    let attached_type_choice = resolution
        == Some(&crate::chosen_creature_type::attached_resolution())
        && contributions == [Some(&crate::chosen_creature_type::attached_contribution())];
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || ability.trigger.is_some()
        || !(source_type_choice || attached_type_choice)
    {
        return Err(invalid());
    }
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let mut tokens = TokenBuilder::default();
    tokens.extend(ability_activation_prefix(catalog, face, ability)?);
    tokens.text(if attached_type_choice {
        "Enchanted creature becomes the creature type of your choice until end of turn."
    } else {
        "This creature becomes the creature type of your choice until end of turn."
    });
    tokens.extend(activation_suffix(catalog, face, activation));
    Ok(tokens.finish())
}
