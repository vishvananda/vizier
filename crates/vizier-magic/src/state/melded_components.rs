//! A melded permanent retains two physical fronts when it leaves the battlefield.
use super::{
    CardLikeRepresentation, CardSubstrate, ComponentArrangement, FaceOrientation, MagicState,
    ZoneChangeError,
};
use std::sync::Arc;
use vizier_content_magic::DefinitionCatalog;

pub(super) fn parts(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    card: &CardLikeRepresentation,
) -> Result<Option<Vec<CardLikeRepresentation>>, ZoneChangeError> {
    let CardSubstrate::Components {
        definition,
        components,
        arrangement: ComponentArrangement::Melded { result },
    } = &card.substrate
    else {
        return Ok(None);
    };
    let pair = catalog
        .meld_pair(*result)
        .ok_or(ZoneChangeError::ComponentMismatch)?;
    if *definition != *result || pair.result != *result || components.len() != 2 {
        return Err(ZoneChangeError::ComponentMismatch);
    }
    let mut definitions = Vec::new();
    let mut parts = Vec::new();
    for component in components.iter() {
        let physical = state
            .components
            .get(*component)
            .ok_or(ZoneChangeError::MissingCardComponent)?;
        let printed = catalog
            .card(physical.definition)
            .ok_or(ZoneChangeError::ComponentMismatch)?;
        definitions.push(physical.definition);
        let mut face = card.face.clone();
        face.face = printed.default_face;
        face.face_down = None;
        face.orientation = FaceOrientation::Normal;
        face.cast_method = None;
        face.mask_payment = None;
        parts.push(CardLikeRepresentation {
            substrate: CardSubstrate::Components {
                definition: physical.definition,
                components: Arc::new(vec![*component]),
                arrangement: ComponentArrangement::Single {
                    component: *component,
                },
            },
            face,
            copy: None,
        });
    }
    definitions.sort();
    if definitions.as_slice() != pair.parts {
        return Err(ZoneChangeError::ComponentMismatch);
    }
    Ok(Some(parts))
}
