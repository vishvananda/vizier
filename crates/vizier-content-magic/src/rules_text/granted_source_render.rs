use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticObjectRelation, StaticOperation,
    decode_static_operation,
};

pub(super) fn attached_granted_source_type(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Option<String> {
    let type_id = attached_granted_source_type_id(catalog, face, ability)?;
    Some(
        catalog
            .registries
            .card_types
            .get(type_id)?
            .external_id
            .to_ascii_lowercase(),
    )
}

pub(super) fn attached_granted_source_type_id(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Option<crate::CardTypeId> {
    face.abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|source| source.static_contributions.iter())
        .find_map(|contribution| {
            if contribution.selector.object_relation != StaticObjectRelation::AttachedToSource {
                return None;
            }

            let program = catalog.program(contribution.program)?;
            let StaticOperation::GrantAbility { ordinal, .. } =
                decode_static_operation(program).ok()?
            else {
                return None;
            };
            if ordinal != ability.ordinal {
                return None;
            }

            let [type_id] = contribution.selector.permanent_types.as_slice() else {
                return None;
            };
            Some(*type_id)
        })
}
