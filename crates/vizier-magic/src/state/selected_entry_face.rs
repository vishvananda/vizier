use super::{CardLikeRepresentation, FaceOrientation};
use vizier_content_magic::{DefinitionCatalog, FaceDefId, Layout};

pub(super) fn select(
    catalog: &DefinitionCatalog,
    card: &mut CardLikeRepresentation,
    face: FaceDefId,
) {
    card.face.face = face;
    card.face.orientation = if card
        .card_definition()
        .and_then(|id| catalog.card(id))
        .is_some_and(|definition| {
            definition.layout == Layout::Transform && definition.faces.get(1) == Some(&face)
        }) {
        FaceOrientation::Transformed
    } else {
        FaceOrientation::Normal
    };
}
