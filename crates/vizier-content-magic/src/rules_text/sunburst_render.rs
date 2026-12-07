//! Reconstruct the keyword only from its complete typed entry contract.
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefId, AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if ids.len() < 2
        || !ids.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                super::artifact_animation_render::mechanic_name(catalog, ability)
                    == Some("keyword.sunburst.entry")
            })
        })
    {
        return Ok(None);
    }
    for id in ids {
        let ability = catalog
            .ability(*id)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        let program = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id));
        if program.and_then(crate::sunburst::decode).is_none() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "sunburst group contract",
            ));
        }
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: vec![RulesTextToken::Text(format!(
            "Sunburst{}",
            ", sunburst".repeat(ids.len() - 1)
        ))],
    }))
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("sunburst entry contract");
    let program = catalog
        .program(ability.programs.replacement.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if crate::sunburst::decode(program).is_none() {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Sunburst".to_owned())])
}
