//! Locate numbered devour among the source's ordered keyword metadata.
use crate::{AbilityDefinition, DefinitionCatalog, KeywordAbilityId, StaticOperation};

pub(super) fn precedes_intrinsic(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    ability: &AbilityDefinition,
    first_intrinsic: usize,
) -> Option<bool> {
    let program = catalog.program(ability.programs.replacement?)?;
    let name = match crate::decode_static_operation(program).ok()? {
        StaticOperation::Amplify { .. } => "Amplify",
        StaticOperation::Devour { .. } | StaticOperation::DevourPerDevoured => "Devour",
        StaticOperation::Riot => "Riot",
        StaticOperation::Tribute { .. } => "Tribute",
        _ => return None,
    };
    Some(
        keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == name)
            })
            .is_some_and(|position| position < first_intrinsic),
    )
}
