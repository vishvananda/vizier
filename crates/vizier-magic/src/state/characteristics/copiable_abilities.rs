//! Read printed abilities without copying unrelated characteristic vectors.
use std::borrow::Cow;

use vizier_content_magic::{
    AbilityDefId, CardDefId, ColorSet, DefinitionCatalog, FaceDefId, FaceDefinition,
};

use super::{
    CharacteristicError, CharacteristicRules, GameInt, ObjectState, copiable_values_for_object,
    evaluate_number, face_has_characteristic_count, printed_face_colors, role_chosen_x,
};
use crate::state::{CardSubstrate, ComponentArrangement};

/// Validation and scalar evaluation shared by owned values and borrowed views.
/// Reading only abilities must still refuse an invalid face or numeric input.
pub(super) struct PrintedValues<'a> {
    pub(super) face: &'a FaceDefinition,
    pub(super) colors: ColorSet,
    pub(super) power: Option<GameInt>,
    pub(super) toughness: Option<GameInt>,
    pub(super) loyalty: Option<GameInt>,
    pub(super) defense: Option<GameInt>,
}

impl<'a> PrintedValues<'a> {
    pub(super) fn read(
        catalog: &'a DefinitionCatalog,
        definition: CardDefId,
        face: FaceDefId,
        chosen_x: Option<GameInt>,
    ) -> Result<Self, CharacteristicError> {
        catalog
            .card(definition)
            .ok_or(CharacteristicError::UnknownDefinition)?;
        let face = catalog.face(face).ok_or(CharacteristicError::UnknownFace)?;
        if face.card != definition {
            return Err(CharacteristicError::FaceDefinitionMismatch);
        }
        let characteristic_defining = face_has_characteristic_count(catalog, &face.abilities)?;
        Ok(Self {
            face,
            colors: printed_face_colors(catalog, face.id)?,
            power: evaluate_number(face.power.as_ref(), chosen_x, characteristic_defining)?,
            toughness: evaluate_number(face.toughness.as_ref(), chosen_x, characteristic_defining)?,
            // X is zero wherever no cast announced it (rule 107.3).
            loyalty: evaluate_number(
                face.loyalty.as_ref(),
                Some(chosen_x.unwrap_or(GameInt::ZERO)),
                false,
            )?,
            defense: evaluate_number(face.defense.as_ref(), chosen_x, false)?,
        })
    }
}

pub(crate) fn copiable_ability_ids<'a>(
    object: &'a ObjectState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<Cow<'a, [AbilityDefId]>, CharacteristicError> {
    let abilities = ability_ids(object, catalog, rules);
    if crate::state::verifying_memos() {
        let values = copiable_values_for_object(object, catalog, rules);
        assert_eq!(
            abilities.as_ref().map(AsRef::as_ref),
            values.as_ref().map(|values| values.abilities.as_slice()),
            "borrowed copiable abilities"
        );
    }
    abilities
}

fn ability_ids<'a>(
    object: &'a ObjectState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<Cow<'a, [AbilityDefId]>, CharacteristicError> {
    if let Some(card) = object.representation.card_like()
        && card.copy.is_none()
        && card.face.face_down.is_none()
    {
        let definition = match &card.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { .. },
                ..
            }
            | CardSubstrate::Token { .. }
            | CardSubstrate::Opaque { .. } => None,
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => Some(*definition),
        };
        if let Some(definition) = definition {
            let values = PrintedValues::read(
                catalog,
                definition,
                card.face.face,
                role_chosen_x(&object.role),
            )?;
            return Ok(Cow::Borrowed(&values.face.abilities));
        }
    }
    // Copy, face-down, transformed tokens and merged objects retain the full
    // copiable-value path, including their validation and ordering rules.
    copiable_values_for_object(object, catalog, rules)
        .map(|values| Cow::Owned(values.abilities.into_vec()))
}

#[cfg(test)]
#[path = "copiable_abilities_tests.rs"]
mod tests;
