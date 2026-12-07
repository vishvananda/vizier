//! Decode the spell form of ascend without consulting Oracle text.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    if ability.kind != AbilityKind::Spell || program != Some(&crate::ascend_program::spell()) {
        return Err(RulesTextErrorKind::InvalidProgramShape("ascend spell"));
    }
    Ok(vec![RulesTextToken::Text("Ascend".to_owned())])
}
