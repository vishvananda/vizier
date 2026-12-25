//! A self-granted ability occupies the printed position of its granting ability.
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, DefinitionCatalog, StaticObjectRelation, StaticOperation,
};

pub(super) fn printed_ordinal(
    catalog: &DefinitionCatalog,
    intrinsic: &[AbilityDefId],
    granted: &AbilityDefinition,
) -> Option<u32> {
    intrinsic
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .find_map(|parent| {
            if parent.owner != granted.owner {
                return None;
            }
            parent.static_contributions.iter().find_map(|contribution| {
                if contribution.selector.object_relation != StaticObjectRelation::Source {
                    return None;
                }
                matches!(
                catalog.static_operations(contribution.program),
                Ok([StaticOperation::GrantAbility { ordinal, .. }]) if *ordinal == granted.ordinal
            )
            .then_some(parent.ordinal)
            })
        })
}
