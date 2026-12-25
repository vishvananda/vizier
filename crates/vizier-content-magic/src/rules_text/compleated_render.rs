//! The keyword, from its complete typed declaration.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id));
    if program.and_then(crate::compleated::decode).is_none() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "compleated declaration",
        ));
    }
    Ok(vec![RulesTextToken::Text("Compleated".to_owned())])
}
