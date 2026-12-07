//! Render the announced target groups of one destruction instruction.
use super::{
    AbilityDefinition, DefinitionCatalog, ProgramDecoder, RulesTextErrorKind, RulesTextToken,
    TokenBuilder, resolution_program, target_phrase,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .destroy_announced_targets(ability.targets.len())?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional destruction regeneration policy",
        ));
    }
    render_announced(catalog, ability, true)
}

pub(super) fn render_announced(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    regeneration_allowed: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    output.text("Destroy ");
    for (index, target) in ability.targets.iter().enumerate() {
        if index > 0 {
            output.text(if index == ability.targets.len() - 1 {
                if ability.targets.len() == 2 {
                    " and "
                } else {
                    ", and "
                }
            } else {
                ", "
            });
        }
        output.text(if target.minimum == 0 {
            "up to one target "
        } else {
            "target "
        });
        output.extend(target_phrase(catalog, target)?);
    }
    output.text(".");
    if !regeneration_allowed {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}
