use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("speed draw and life loss");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid.clone())?;
    let trigger = ability.trigger.as_ref().ok_or(invalid.clone())?;
    if *program != crate::speed_program::draw_and_lose_life()
        || trigger.step != Some(crate::TriggerStep::End)
        || trigger.controller_scope != crate::TriggerControllerScope::SourceController
    {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, you draw X cards and lose X life, where X is your speed.");
    Ok(output.finish())
}
