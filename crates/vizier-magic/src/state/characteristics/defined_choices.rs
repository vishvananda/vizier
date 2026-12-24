//! A characteristic-defining ability that repeats the choice made as its
//! object entered (rules 604.3 and 607.2d). Without a choice it states
//! nothing.
use vizier_content_magic::{CardTypeChangeMode, ColorSet, DefinedChoice, DefinitionCatalog};
use vizier_core::ObjectId;

use super::{CharacteristicError, CharacteristicRules, CurrentCharacteristics};
use crate::state::MagicState;

pub(super) fn apply(
    state: &MagicState,
    object: ObjectId,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let choices: Vec<_> =
        vizier_content_magic::defined_characteristics(catalog, &current.abilities)
            .filter_map(|(_, choice, _)| choice)
            .collect();
    for choice in choices {
        match choice {
            DefinedChoice::Color => {
                if let Some(chosen) = super::permanent_condition::chosen_color(state, object, 0)
                    && let Ok(colors) = ColorSet::from_bits(chosen.runtime_bit())
                {
                    current.colors = colors;
                }
            }
            DefinedChoice::CreatureType | DefinedChoice::BasicLandType => {
                super::effect_card_types::apply_source_chosen_subtype(
                    state,
                    catalog,
                    object,
                    current,
                    choice == DefinedChoice::BasicLandType,
                    CardTypeChangeMode::RetainExisting,
                )?;
                super::land_types::grant_basic_land_mana(catalog, rules, current);
            }
            // The base characteristics hold these already; no choice is
            // recorded.
            DefinedChoice::EveryCreatureType => {}
        }
    }
    Ok(())
}
