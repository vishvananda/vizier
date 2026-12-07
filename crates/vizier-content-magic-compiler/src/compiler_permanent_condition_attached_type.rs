use crate::{
    CatalogError, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
    PermanentType, SemanticRegistries,
};

fn lower(
    registries: &SemanticRegistries,
    permanent_type: PermanentType,
    negated: bool,
) -> Result<PermanentSetCondition, CatalogError> {
    Ok(PermanentSetCondition {
        negated,
        quantifier: PermanentSetQuantifier::AttachedObjectHasCardType(
            registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .ok_or(CatalogError::MissingSemantic)?,
        ),
        predicate: PermanentSetPredicate::default(),
    })
}

pub(super) fn lower_condition(
    registries: &SemanticRegistries,
    condition: &crate::EffectCondition,
    negated: bool,
) -> Option<Result<PermanentSetCondition, CatalogError>> {
    let quantifier = match condition {
        crate::EffectCondition::AttachedObjectHasPermanentType(kind) => {
            return Some(lower(registries, *kind, negated));
        }
        crate::EffectCondition::AttachedObjectHasOtherAura => {
            PermanentSetQuantifier::AttachedObjectHasOtherAura
        }
        crate::EffectCondition::AttachedObjectIsBasicLand(land_type) => {
            return Some(Ok(PermanentSetCondition {
                negated,
                quantifier: PermanentSetQuantifier::AnyPermanent,
                predicate: PermanentSetPredicate {
                    attached_basic_land_type: Some(*land_type),
                    ..PermanentSetPredicate::default()
                },
            }));
        }
        crate::EffectCondition::AttachedObjectHasColor(color) => {
            PermanentSetQuantifier::AttachedObjectHasColor(*color)
        }
        crate::EffectCondition::AttachedObjectControllerControlsAnother(kind) => {
            let Some(id) = registries.card_types.id_for(kind.oracle_name()) else {
                return Some(Err(CatalogError::MissingSemantic));
            };
            PermanentSetQuantifier::AttachedObjectControllerControlsAnother(id)
        }
        _ => return None,
    };
    Some(Ok(PermanentSetCondition {
        negated,
        quantifier,
        predicate: PermanentSetPredicate::default(),
    }))
}
