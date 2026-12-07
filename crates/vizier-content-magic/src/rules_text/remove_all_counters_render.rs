//! Render the canonical Aura-entry tap and remove-all-counters trigger.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityTrait, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached entry remove all counters");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if !crate::source_zone_trigger_contract::valid(catalog, ability, true, program, 0)
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !crate::is_remove_all_counters_program(program)
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "When this Aura enters, tap enchanted creature and remove all counters from it.".to_owned(),
    )])
}
