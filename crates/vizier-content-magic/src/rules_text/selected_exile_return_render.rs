//! Render a selected battlefield group and its scheduled exile-arrival return.
use super::super::fragments::{TokenBuilder, source_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("selected exile and delayed return");
    let primary = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .and_then(|other| other.programs.resolution)
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !ability.targets.is_empty()
        || *primary != crate::selected_owned_nonland_exile_return_program()
        || *linked != crate::captured_exile_set_return_to_battlefield_program()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, exile any number of other nonland permanents you own and control. Return those cards to the battlefield at the beginning of the next end step.");
    Ok(output.finish())
}
