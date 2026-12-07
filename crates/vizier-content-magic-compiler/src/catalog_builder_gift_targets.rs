use super::{CatalogError, SemanticRegistries, TargetPredicate, spell_card_types_predicate};

pub(super) fn predicate(
    registries: &SemanticRegistries,
    types: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let TargetPredicate::SpellTypes(types) = spell_card_types_predicate(registries, types)? else {
        unreachable!("canonical spell types")
    };
    Ok(TargetPredicate::GiftConditionalSpellTypes(types))
}

pub(super) fn lower(
    registries: &SemanticRegistries,
    spec: &crate::TargetSpecPredicate,
) -> Option<Result<TargetPredicate, CatalogError>> {
    Some(match spec {
        crate::TargetSpecPredicate::GiftConditionalSpellTypes(types) => {
            predicate(registries, types)
        }
        crate::TargetSpecPredicate::OpponentPermanentTypes(types) => {
            super::card_type_ids(registries, types).map(TargetPredicate::OpponentPermanentTypes)
        }
        _ => return None,
    })
}
