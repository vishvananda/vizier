//! Source-blind rendering of the recipe and its material-dependent mana.
use super::{
    fragments::{TokenBuilder, ability_activation_prefix},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::craft::{CraftMaterial, CraftRecipe};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, ActivationSourceDisposition, ActivationTiming,
    AdditionalCostDefinition, DefinitionCatalog,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("craft");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [AdditionalCostDefinition::CraftMaterials(recipe)] = ability.additional_costs.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || activation.timing != ActivationTiming::Sorcery
        || activation.source_disposition != ActivationSourceDisposition::Exile
        || activation.taps_source
        || !ability.targets.is_empty()
        || program != &crate::craft::return_transformed()
    {
        return Err(invalid());
    }
    let cost = activation.mana_cost.ok_or_else(invalid)?;
    let mut mana = super::fragments::mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        mana.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let mut output = TokenBuilder::default();
    output.text("Craft with ");
    output.text(recipe_text(catalog, recipe)?);
    output.text(" ");
    output.extend(mana.clone());
    if reminder {
        output.text(" (");
        output.extend(mana);
        output.text(", Exile this artifact, ");
        output.text(material_cost_text(catalog, recipe)?);
        output.text(
            ": Return this card transformed under its owner's control. Craft only as a sorcery.)",
        );
    }
    Ok(output.finish())
}

pub(super) fn mana(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("craft colors mana");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || !ability
            .activation
            .as_ref()
            .is_some_and(|a| a.is_mana_ability)
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || program != &crate::craft::colors_mana()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("For each color among the exiled cards used to craft this creature, add one mana of that color.");
    Ok(output.finish())
}

fn material_name(
    catalog: &DefinitionCatalog,
    material: &CraftMaterial,
) -> Result<String, RulesTextErrorKind> {
    Ok(match material {
        CraftMaterial::Any => String::new(),
        CraftMaterial::NonlandWithActivatedAbility => "nonland with activated abilities".to_owned(),
        CraftMaterial::PermanentType(kind) => kind.oracle_name().to_ascii_lowercase(),
        CraftMaterial::Subtype(id) => catalog
            .registries
            .subtypes
            .get(*id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("craft subtype"))?
            .external_id
            .clone(),
    })
}

fn word(count: usize) -> &'static str {
    match count {
        1 => "one",
        2 => "two",
        3 => "three",
        4 => "four",
        5 => "five",
        6 => "six",
        _ => "many",
    }
}

fn recipe_text(
    catalog: &DefinitionCatalog,
    recipe: &CraftRecipe,
) -> Result<String, RulesTextErrorKind> {
    if !recipe.valid() {
        return Err(RulesTextErrorKind::InvalidProgramShape("craft recipe"));
    }
    let names = recipe
        .materials
        .iter()
        .map(|m| {
            material_name(catalog, m).map(|name| {
                if matches!(m, CraftMaterial::Subtype(_)) {
                    let article = if name.starts_with(['A', 'E', 'I', 'O', 'U']) {
                        "an"
                    } else {
                        "a"
                    };
                    format!("{article} {name}")
                } else {
                    name
                }
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if names.windows(2).all(|pair| pair[0] == pair[1]) {
        let name = &names[0];
        if recipe.repeat_last {
            return Ok(format!(
                "{} or more{}",
                word(names.len()),
                if name.is_empty() {
                    String::new()
                } else {
                    format!(" {}", plural_material(name))
                }
            ));
        }
        if names.len() == 1 {
            return Ok(name.clone());
        }
        return Ok(format!(
            "{} {}{}",
            word(names.len()),
            plural_material(name),
            if recipe.distinct_creature_types {
                " with different creature types"
            } else {
                ""
            }
        ));
    }
    let last = names.last().expect("valid recipe");
    Ok(format!(
        "{}, and {last}",
        names[..names.len() - 1].join(", ")
    ))
}

pub(super) fn material_cost_text(
    catalog: &DefinitionCatalog,
    recipe: &CraftRecipe,
) -> Result<String, RulesTextErrorKind> {
    if recipe.repeat_last && recipe.materials == [CraftMaterial::Any] {
        return Ok(
            "Exile one or more other permanents you control and/or cards from your graveyard"
                .to_owned(),
        );
    }
    let recipe = recipe_text(catalog, recipe)?;
    Ok(format!(
        "Exile {recipe} from among other permanents you control and/or cards from your graveyard"
    ))
}

fn plural_material(name: &str) -> String {
    if let Some((head, predicate)) = name.split_once(" with ") {
        format!("{head}s with {predicate}")
    } else {
        format!("{name}s")
    }
}
