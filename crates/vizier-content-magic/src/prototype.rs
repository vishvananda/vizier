//! Prototype stores its alternative characteristic set in a logical catalog face.
//! This is not a double-faced card: both sets have the same name, types and abilities.
use crate::{CardDefId, DefinitionCatalog, FaceDefinition, Layout};

#[must_use]
pub fn prototype_face(catalog: &DefinitionCatalog, card: CardDefId) -> Option<&FaceDefinition> {
    let card = catalog.card(card)?;
    if card.layout != Layout::Prototype || card.faces.len() != 2 {
        return None;
    }
    catalog.face(card.faces[1])
}
