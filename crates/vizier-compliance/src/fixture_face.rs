//! Interpret the existing front/back fixture vocabulary at the typed face boundary.
use crate::ComplianceError;
use vizier_magic::{
    CardPack,
    state::{FaceOrientation, ObjectState},
};

pub(super) fn apply(
    object: &mut ObjectState,
    face: Option<&vizier_protocol::vizier::test::compliance::v1::FaceDescriptor>,
    pack: &CardPack,
) -> Result<(), ComplianceError> {
    let Some(face) = face else {
        return Ok(());
    };
    let index = match face.face.as_str() {
        "front" => 0,
        "back" => 1,
        _ => {
            return Err(ComplianceError::unsupported(
                "fixture face must be front or back",
            ));
        }
    };
    let vizier_magic::state::Representation::CardLike(card) = &mut object.representation else {
        return Err(ComplianceError::invalid(
            "fixture face requires card representation",
        ));
    };
    let definition = card
        .card_definition()
        .and_then(|id| pack.catalog().card(id))
        .ok_or_else(|| ComplianceError::invalid("fixture face requires card definition"))?;
    let selected = definition
        .faces
        .get(index)
        .copied()
        .ok_or_else(|| ComplianceError::invalid("fixture face does not exist"))?;
    card.face.face = selected;
    card.face.orientation = if index == 1 && definition.layout == vizier_content_magic::Layout::Flip
    {
        FaceOrientation::Flipped
    } else if index == 1 && definition.layout == vizier_content_magic::Layout::Transform {
        FaceOrientation::Transformed
    } else {
        FaceOrientation::Normal
    };
    Ok(())
}

/// The fixture name of the face that a card shows, the inverse of `apply`.
/// A token or an opaque card has no fixture face of its own.
pub(crate) fn shown(
    card: &vizier_magic::state::CardLikeRepresentation,
    pack: &CardPack,
) -> Option<&'static str> {
    let definition = pack.catalog().card(card.card_definition()?)?;
    match definition
        .faces
        .iter()
        .position(|face| *face == card.face.face)?
    {
        0 => Some("front"),
        1 => Some("back"),
        _ => None,
    }
}
