use super::{CharacteristicError, CurrentCharacteristics, TypedValue};
use vizier_content_magic::{DefinitionCatalog, GrantedKeyword};

pub(super) fn apply(
    catalog: &DefinitionCatalog,
    operation: super::CharacteristicEffectOperation,
    captures: &[TypedValue],
    object: vizier_core::ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    match operation {
        super::CharacteristicEffectOperation::GrantKeyword {
            target_capture,
            keyword_capture,
        } => {
            if super::captures::captured_object(captures, target_capture)? == object {
                let keyword = super::captures::captured_keyword(captures, keyword_capture)?;
                if let Err(index) = current.keywords.binary_search(&keyword) {
                    current.keywords.insert(index, keyword);
                }
            }
        }
        super::CharacteristicEffectOperation::RemoveKeyword { keyword_capture } => {
            let keyword = super::captures::captured_keyword(captures, keyword_capture)?;
            if let Ok(index) = current.keywords.binary_search(&keyword) {
                current.keywords.remove(index);
            }
            if catalog
                .registries
                .keywords
                .id_for(GrantedKeyword::Flanking.oracle_name())
                == Some(keyword)
            {
                current.abilities.retain(|id| {
                    catalog.ability(*id).is_none_or(|ability| {
                        !vizier_content_magic::flanking::is_flanking(catalog, ability)
                    })
                });
            }
            if catalog
                .registries
                .keywords
                .id_for(GrantedKeyword::Landwalk.oracle_name())
                == Some(keyword)
            {
                remove_all_landwalk(catalog, current);
            }
            if catalog
                .registries
                .keywords
                .id_for(GrantedKeyword::BandsWithOther.oracle_name())
                == Some(keyword)
                && let Some(legendary) = catalog
                    .registries
                    .keywords
                    .id_for(GrantedKeyword::BandsWithOtherLegendary.oracle_name())
                && let Ok(index) = current.keywords.binary_search(&legendary)
            {
                current.keywords.remove(index);
            }
        }
        _ => unreachable!("keyword helper received another operation"),
    }
    Ok(())
}

/// Remove every landwalk keyword, landwalk static restriction, and granted
/// landwalk type from `current` in layer 6 (rule 702.14).
pub(super) fn remove_all_landwalk(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    for land_type in vizier_content_magic::BasicLandType::ALL {
        if let Some(id) = catalog
            .registries
            .keywords
            .id_for(land_type.landwalk_name())
            && let Ok(index) = current.keywords.binary_search(&id)
        {
            current.keywords.remove(index);
        }
    }
    for quality in vizier_content_magic::LandwalkLandQuality::ALL {
        if let Some(id) = catalog.registries.keywords.id_for(quality.oracle_name())
            && let Ok(index) = current.keywords.binary_search(&id)
        {
            current.keywords.remove(index);
        }
    }
    if let Some(id) = catalog
        .registries
        .keywords
        .id_for(GrantedKeyword::Landwalk.oracle_name())
        && let Ok(index) = current.keywords.binary_search(&id)
    {
        current.keywords.remove(index);
    }
    remove_landwalk_abilities(catalog, current);
}

/// Remove landwalk static restrictions and granted landwalk types from
/// `current` in layer 6 (rule 702.14).
pub(super) fn remove_landwalk_abilities(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    current.abilities.retain(|id| {
        let Some(definition) = catalog.ability(*id) else {
            return true;
        };
        !definition.programs.continuous.iter().any(|program_id| {
            catalog.program(*program_id).is_some_and(|program| {
                matches!(
                    vizier_content_magic::decode_static_restriction(program),
                    Ok(
                        vizier_content_magic::StaticRestriction::LandwalkSubtype { .. }
                            | vizier_content_magic::StaticRestriction::LandwalkLandQuality(_)
                            | vizier_content_magic::StaticRestriction::SnowLandwalkSubtype { .. }
                    )
                )
            })
        })
    });
    current.landwalk_land_types.clear();
    current.landwalk_snow_land_types.clear();
}
