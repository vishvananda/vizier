//! Craft recipes lower to the common typed payment owner.
use crate::{
    AbilityAst, AbilitySpec, ActivationSourceDisposition, ActivationTiming, AdditionalCostSpec,
    EffectSpec,
};
use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};

pub(super) fn crafted_abilities() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::ActivatedAbilitiesFromCards(
            crate::activated_ability_cards::Source::CraftedExileOnceEachTurn,
        )),
        "static.crafted_activated_abilities",
        "continuous.crafted_activated_abilities",
    )
}

pub(super) fn craft_activation(
    mut activation: crate::ActivationSpec,
    recipe: CraftRecipe<String>,
) -> (AbilityAst, &'static str, &'static str) {
    activation.source_disposition = ActivationSourceDisposition::Exile;
    activation.timing = ActivationTiming::Sorcery;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CraftMaterials(recipe),
            )],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CraftReturnTransformed],
            duration: None,
        },
        "keyword.craft",
        "craft.return_transformed",
    )
}

pub(super) fn crafted_colors_mana(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_ability = true;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CraftColorsMana],
            duration: None,
        },
        "activated.crafted_colors_mana",
        "craft.colors_mana",
    )
}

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
