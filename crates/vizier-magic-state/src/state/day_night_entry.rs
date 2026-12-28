use super::{CardLikeRepresentation, DayNight, FaceOrientation};
use vizier_content_magic::{DefinitionCatalog, FaceDefId, KeywordAbilityId, Layout};

pub(super) fn select_face(
    catalog: &DefinitionCatalog,
    designation: DayNight,
    daybound: Option<KeywordAbilityId>,
    card: &mut CardLikeRepresentation,
) {
    if designation != DayNight::Night || card.face.face_down.is_some() {
        return;
    }
    if super::token_has_two_faces(card, catalog) {
        // A token copy that is made at night enters on its night face.
        if card.face.orientation == FaceOrientation::Normal
            && let Some(copy) = &mut card.copy
            && daybound.is_some_and(|id| copy.copiable.keywords.contains(&id))
        {
            card.face.face = FaceDefId::from_index(1);
            card.face.orientation = FaceOrientation::Transformed;
            super::turn_over(copy);
        }
        return;
    }
    let Some(definition) = card.card_definition().and_then(|id| catalog.card(id)) else {
        return;
    };
    if definition.layout != Layout::Transform {
        return;
    }
    let [front, back] = definition.faces.as_slice() else {
        return;
    };
    let keywords = card
        .copy
        .as_ref()
        .map(|copy| copy.copiable.keywords.as_slice())
        .or_else(|| {
            catalog
                .face(card.face.face)
                .map(|face| face.keywords.as_slice())
        });
    if card.face.face == *front
        && daybound.is_some_and(|id| keywords.is_some_and(|keys| keys.contains(&id)))
    {
        card.face.face = *back;
        card.face.orientation = FaceOrientation::Transformed;
    }
}
