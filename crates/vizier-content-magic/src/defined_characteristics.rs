//! The types and colors that a characteristic-defining ability states about
//! its own object. It applies in every zone and before the other effects of
//! its layer (rules 604.3 and 613.3), so a face states the constant part of
//! it wherever the face is read.

use crate::{
    AbilityDefId, AbilityTrait, AbilityZone, ColorSet, DefinedChoice, DefinitionCatalog,
    StaticOperation, TypeLine,
};

/// The defining statements of these abilities.
pub fn defined_characteristics<'a>(
    catalog: &'a DefinitionCatalog,
    abilities: &'a [AbilityDefId],
) -> impl Iterator<Item = (u8, Option<DefinedChoice>, [Option<&'static str>; 4])> + 'a {
    abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| {
            !ability.static_contributions.is_empty()
                && ability
                    .traits
                    .contains(&AbilityTrait::CharacteristicDefining)
                && ability.active_zones.zones.contains(&AbilityZone::Any)
        })
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(move |contribution| {
            let Ok(
                [
                    StaticOperation::DefineCharacteristics {
                        colors,
                        choice,
                        subtypes,
                    },
                ],
            ) = catalog.static_operations(contribution.program)
            else {
                return None;
            };
            Some((*colors, *choice, *subtypes))
        })
}

/// The colors and subtypes that need no recorded choice.
pub fn apply_defined_characteristics(
    catalog: &DefinitionCatalog,
    abilities: &[AbilityDefId],
    type_line: &mut TypeLine,
    colors: &mut ColorSet,
) {
    if abilities.is_empty() {
        return;
    }
    for (mask, choice, subtypes) in defined_characteristics(catalog, abilities) {
        if mask != 0 {
            *colors = ColorSet::from_bits(mask).unwrap_or(*colors);
        }
        add_subtypes(catalog, type_line, choice, subtypes);
    }
}

/// The colors that defining abilities state without cloning a type line.
pub fn apply_defined_colors(
    catalog: &DefinitionCatalog,
    abilities: &[AbilityDefId],
    colors: &mut ColorSet,
) {
    if abilities.is_empty() {
        return;
    }
    for (mask, _, _) in defined_characteristics(catalog, abilities) {
        if mask != 0 {
            *colors = ColorSet::from_bits(mask).unwrap_or(*colors);
        }
    }
}

/// The subtypes that the defining abilities state without a choice.
pub fn apply_defined_subtypes(
    catalog: &DefinitionCatalog,
    abilities: &[AbilityDefId],
    type_line: &mut TypeLine,
) {
    if abilities.is_empty() {
        return;
    }
    for (_, choice, subtypes) in defined_characteristics(catalog, abilities) {
        add_subtypes(catalog, type_line, choice, subtypes);
    }
}

fn add_subtypes(
    catalog: &DefinitionCatalog,
    type_line: &mut TypeLine,
    choice: Option<DefinedChoice>,
    subtypes: [Option<&'static str>; 4],
) {
    let every = (choice == Some(DefinedChoice::EveryCreatureType))
        .then(|| crate::CREATURE_SUBTYPES.lines());
    let added = subtypes
        .into_iter()
        .flatten()
        .chain(every.into_iter().flatten())
        .filter_map(|name| catalog.registries.subtypes.id_for(name));
    let before = type_line.subtypes.len();
    type_line.subtypes.extend(added);
    if type_line.subtypes.len() != before {
        type_line.subtypes.sort_unstable();
        type_line.subtypes.dedup();
    }
}
