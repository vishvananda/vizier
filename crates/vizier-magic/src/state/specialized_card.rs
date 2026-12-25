//! A card that becomes another definition of its specialize family.
//!
//! No rule of the Comprehensive Rules covers this digital change. It writes
//! the definition of the physical card and the face of its object, so the card
//! keeps the version as it changes zones.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::sync::Arc;

use vizier_content_magic::{CardDefId, FaceDefId};
use vizier_core::ObjectId;

use super::{
    CardComponentId, CardLikeRepresentation, CardSubstrate, ComponentArrangement, EventApplyError,
    MagicState, Representation,
};

/// The change of one card: its object, its physical card, and the definition
/// and face before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardSpecialization {
    pub object: ObjectId,
    pub component: CardComponentId,
    pub definitions: [CardDefId; 2],
    pub faces: [FaceDefId; 2],
}

pub(super) fn apply(
    state: &mut MagicState,
    change: CardSpecialization,
) -> Result<(), EventApplyError> {
    let [before, after] = change.definitions;
    let physical = Arc::make_mut(&mut state.components)
        .get_mut(change.component)
        .ok_or(EventApplyError::UnknownComponent)?;
    if physical.definition != before {
        return Err(EventApplyError::IdentityMismatch);
    }
    physical.definition = after;
    let game = {
        let object = state
            .objects_mut()
            .get_mut(change.object)
            .ok_or(EventApplyError::UnknownObject)?;
        let Representation::CardLike(card) = &mut object.representation else {
            return Err(EventApplyError::IdentityMismatch);
        };
        if !rewrite(card, change) {
            return Err(EventApplyError::IdentityMismatch);
        }
        object.game
    };
    state.invalidate_static_contribution_source_index_in(game);
    Ok(())
}

/// Rewrites the part that is the physical card. A merged permanent holds it in
/// one of its parts, and the face of the top part is the face of the whole.
fn rewrite(card: &mut CardLikeRepresentation, change: CardSpecialization) -> bool {
    let [before_face, after_face] = change.faces;
    let CardSubstrate::Components {
        definition,
        components,
        arrangement,
    } = &mut card.substrate
    else {
        return false;
    };
    match arrangement {
        ComponentArrangement::Single { component } => {
            if *component != change.component {
                return false;
            }
            *definition = change.definitions[1];
        }
        ComponentArrangement::Mutated { parts, .. } => {
            let Some(index) = parts
                .iter()
                .position(|part| part.components().contains(&change.component))
            else {
                return false;
            };
            if !rewrite(&mut Arc::make_mut(parts)[index], change) {
                return false;
            }
            if index != 0 {
                return true;
            }
        }
        ComponentArrangement::Merged { .. } => {
            if !components.contains(&change.component) {
                return false;
            }
            *definition = change.definitions[1];
        }
        ComponentArrangement::Melded { .. } => return false,
    }
    if card.face.face == before_face {
        card.face.face = after_face;
    }
    true
}
