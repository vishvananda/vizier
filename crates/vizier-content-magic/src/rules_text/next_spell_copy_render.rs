use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, next_spell_copy};

use super::{RulesTextErrorKind, RulesTextToken, fragments::TokenBuilder};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let payload = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id));
    if payload.and_then(|payload| next_spell_copy::paired_producer(catalog, payload))
        != Some(ability)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "copy the next qualifying spell",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.");
    Ok(output.finish())
}
