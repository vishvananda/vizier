//! Typed cast-cost-dependent target admission.
use super::{
    CatalogError, SemanticRegistries, TargetPredicate, TargetSpecPredicate, card_type_ids,
};

pub(super) fn lower(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Option<Result<TargetPredicate, CatalogError>> {
    let TargetSpecPredicate::TeamworkConditionalManaValue { types, maximum } = predicate else {
        return None;
    };
    Some(card_type_ids(registries, types).map(|types| {
        TargetPredicate::TeamworkConditionalManaValue {
            types,
            maximum: *maximum,
        }
    }))
}
