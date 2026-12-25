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
