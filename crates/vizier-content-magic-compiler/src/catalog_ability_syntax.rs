//! Cold source bindings for definitions and their directly compiled dependencies.
use crate::{
    AbilityDefId, AbilityDefinition, CatalogError, CostExprId, DefinitionCatalog, ManaCostExpr,
    ProgramId,
};
use vizier_content_text::syntax_binding::{SyntaxBinding, bind_definitions};
use vizier_core::Hash256;
use vizier_rules::Program;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilitySource {
    /// Assigned at linking; source ordinals need not be unique (composite rules).
    pub ability: AbilityDefId,
    pub face_index: u32,
    pub ordinal: u32,
    pub source: String,
    pub syntax_form: String,
    pub mechanic_id: String,
    /// Present for an independent clause constraining this linked ability.
    pub context: Option<crate::AbilityContextSource>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedAbility {
    pub definition: AbilityDefinition,
    /// Direct compiled bodies, including deferred conditions and contributions.
    pub programs: Vec<(ProgramId, Program)>,
    pub costs: Vec<(CostExprId, ManaCostExpr)>,
}
pub type AbilityBinding = SyntaxBinding<AbilitySource, LinkedAbility>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityBindings {
    pub catalog_hash: Hash256,
    /// Catalog link order: primary origin, then independent contexts in source order.
    /// Also includes deferred and nonintrinsic definitions with parsed origins.
    pub records: Vec<AbilityBinding>,
}
pub(crate) fn bind(
    expected: Vec<AbilityBinding>,
    catalog: &DefinitionCatalog,
) -> Result<Vec<AbilityBinding>, CatalogError> {
    bind_definitions(expected, |source, expected| {
        project(source, expected, catalog)
    })
    .map_err(|_| CatalogError::InvalidReference)
}
fn project(
    source: &AbilitySource,
    expected: &LinkedAbility,
    catalog: &DefinitionCatalog,
) -> Option<LinkedAbility> {
    let definition = catalog.ability(source.ability)?.clone();
    if definition.ordinal != source.ordinal {
        return None;
    }
    if let Some(context) = &source.context {
        let crate::AbilityOwner::Face(face_id) = definition.owner else {
            return None;
        };
        let face = catalog.face(face_id)?;
        let card = catalog.card(face.card)?;
        if context.face_index != source.face_index
            || card.faces.get(usize::try_from(context.face_index).ok()?) != Some(&face_id)
            || !face.abilities.contains(&definition.id)
            || !context.subject.matches_definition(&definition)
        {
            return None;
        }
    }
    Some(LinkedAbility {
        definition,
        programs: expected
            .programs
            .iter()
            .map(|(id, _)| Some((*id, catalog.program(*id)?.clone())))
            .collect::<Option<_>>()?,
        costs: expected
            .costs
            .iter()
            .map(|(id, _)| Some((*id, catalog.cost(*id)?.clone())))
            .collect::<Option<_>>()?,
    })
}
#[cfg(test)]
#[path = "catalog_ability_syntax_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "catalog_variable_syntax_tests.rs"]
mod variable_tests;
