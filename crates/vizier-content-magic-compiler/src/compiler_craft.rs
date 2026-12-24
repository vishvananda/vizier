//! Craft recipes lower to the common typed payment owner.
use crate::{AbilitySpec, EffectSpec};
use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    match spec.effects.as_slice() {
        [EffectSpec::CraftReturnTransformed] => {
            Some(vizier_content_magic::craft::return_transformed())
        }
        [EffectSpec::CraftColorsMana] => Some(vizier_content_magic::craft::colors_mana()),
        _ => None,
    }
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceActivatedAbility) => {
            hash.bytes(b"trigger.copy-nonmana-activated-ability-v1");
        }
        EffectSpec::CraftReturnTransformed => hash.bytes(b"craft.return-transformed-v1"),
        EffectSpec::CraftColorsMana => hash.bytes(b"craft.colors-mana-v1"),
        _ => return false,
    }
    true
}

pub(crate) fn lower_recipe(
    recipe: &CraftRecipe<String>,
    registries: &vizier_content_magic::SemanticRegistries,
) -> Result<CraftRecipe, vizier_content_magic::CatalogError> {
    let materials = recipe
        .materials
        .iter()
        .map(|material| {
            Ok(match material {
                CraftMaterial::Any => CraftMaterial::Any,
                CraftMaterial::NonlandWithActivatedAbility => {
                    CraftMaterial::NonlandWithActivatedAbility
                }
                CraftMaterial::PermanentType(kind) => CraftMaterial::PermanentType(*kind),
                CraftMaterial::Subtype(name) => CraftMaterial::Subtype(
                    registries
                        .subtypes
                        .id_for(name)
                        .ok_or(vizier_content_magic::CatalogError::InvalidReference)?,
                ),
            })
        })
        .collect::<Result<_, vizier_content_magic::CatalogError>>()?;
    Ok(CraftRecipe {
        materials,
        repeat_last: recipe.repeat_last,
        distinct_creature_types: recipe.distinct_creature_types,
    })
}

#[cfg(test)]
#[path = "compiler_craft_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "compiler_craft_activated_tests.rs"]
pub(crate) mod activated_tests;
