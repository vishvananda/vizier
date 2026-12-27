//! Double-faced tokens (rules 707.8a and 712.9). A token has two faces when its
//! definition states a second one, or when it was made as a copy of a
//! double-faced object. Its copy layers then hold the values of the face that
//! is up, and each keeps those of the other face.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CharacteristicError, CharacteristicRules, CopiableValues, role_chosen_x, values_for_card_like,
    values_for_token,
};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, ComponentArrangement, CopyState, FaceOrientation,
    ObjectState, Representation,
};
use vizier_content_magic::{DefinitionCatalog, Layout};

/// The second face of an object that a token is made a copy of.
pub(crate) struct OtherFace {
    /// The copiable values of the face that is not up.
    pub(crate) values: CopiableValues,
    /// Whether the face that is up is the back face.
    pub(crate) back_up: bool,
    /// Whether the two faces are those of a nonmodal card, so that the back
    /// face has the mana value of the front (rules 712.8e and 712.8f).
    pub(crate) nonmodal: bool,
}

/// Whether the token has two faces (rule 712.9).
pub(crate) fn token_has_two_faces<O, C, T, E>(
    card: &CardLikeRepresentation<O, C, T, E>,
    catalog: &DefinitionCatalog,
) -> bool {
    match &card.substrate {
        CardSubstrate::Token { definition, .. } => {
            card.copy
                .as_ref()
                .is_some_and(|copy| copy.other_face.is_some())
                || catalog
                    .token(*definition)
                    .is_some_and(|token| token.transform_into.is_some())
        }
        CardSubstrate::Opaque { .. }
        | CardSubstrate::Components { .. }
        | CardSubstrate::Virtual { .. } => false,
    }
}

/// The other face of `object`, or nothing for an object with one face. A copy
/// effect on a double-faced object applies to both faces (rule 707.8a).
pub(crate) fn other_face_to_copy(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
) -> Result<Option<OtherFace>, CharacteristicError> {
    let Representation::CardLike(card) = &object.representation else {
        return Ok(None);
    };
    if card.face.face_down.is_some() {
        return Ok(None);
    }
    match &card.substrate {
        CardSubstrate::Token { definition, .. } => {
            if !token_has_two_faces(card, catalog) {
                return Ok(None);
            }
            let back_up = card.face.orientation == FaceOrientation::Transformed;
            let values = match &card.copy {
                // A copy effect applies to both faces.
                Some(copy) => copy.other_face.as_deref().unwrap_or(&copy.copiable).clone(),
                None => values_for_token(
                    catalog,
                    *definition,
                    if back_up {
                        FaceOrientation::Normal
                    } else {
                        FaceOrientation::Transformed
                    },
                    None,
                )?,
            };
            Ok(Some(OtherFace {
                values,
                back_up,
                nonmodal: card
                    .copy
                    .as_ref()
                    .is_none_or(|copy| copy.other_face_nonmodal),
            }))
        }
        CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        }
        | CardSubstrate::Virtual { definition, .. } => {
            let Some(definition) = catalog.card(*definition) else {
                return Ok(None);
            };
            let ([front, back], true) = (
                definition.faces.as_slice(),
                matches!(definition.layout, Layout::Transform | Layout::ModalDfc),
            ) else {
                return Ok(None);
            };
            let back_up = card.face.face == *back;
            let values = if let Some(copy) = &card.copy {
                copy.copiable.clone()
            } else {
                let mut other = card.clone();
                other.face.face = if back_up { *front } else { *back };
                other.face.orientation = if back_up {
                    FaceOrientation::Normal
                } else {
                    FaceOrientation::Transformed
                };
                values_for_card_like(&other, catalog, rules, role_chosen_x(&object.role))?
            };
            // A copy effect states one set of values for both faces.
            let nonmodal = card.copy.is_none() && definition.layout == Layout::Transform;
            Ok(Some(OtherFace {
                values,
                back_up,
                nonmodal,
            }))
        }
        CardSubstrate::Opaque { .. }
        | CardSubstrate::Components {
            arrangement:
                ComponentArrangement::Merged { .. }
                | ComponentArrangement::Melded { .. }
                | ComponentArrangement::Mutated { .. },
            ..
        } => Ok(None),
    }
}

/// The token turned over: in each copy layer the two faces change places.
pub(crate) fn turn_over(copy: &mut CopyState) {
    swap(copy);
    copy.beneath.iter_mut().for_each(swap);
}

fn swap(layer: &mut CopyState) {
    if let Some(other) = &mut layer.other_face {
        std::mem::swap(&mut layer.copiable, &mut **other);
    }
}

/// A later copy effect on a double-faced token applies to both faces, and the
/// token keeps two faces.
pub(crate) fn keep_both_faces(copy: &mut CopyState) {
    let fill = |layer: &mut CopyState| {
        if layer.other_face.is_none() {
            layer.other_face = Some(Box::new(layer.copiable.clone()));
        }
    };
    fill(copy);
    copy.beneath.iter_mut().for_each(fill);
}
