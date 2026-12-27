use super::EngineFault;
use crate::CardPack;
use crate::state::{CopiableValues, GameInt};
use vizier_content_magic::{CardDefId, FaceDefId};

/// The loyalty that a permanent of this card enters with: that of its
/// copiable values, else the printed one of the face that enters, which is
/// the default face where no other is named (rules 306.5b and 712.11b).
pub(super) fn initial_loyalty(
    pack: &CardPack,
    definition: CardDefId,
    face: Option<FaceDefId>,
    copied: Option<&CopiableValues>,
    announced: Option<GameInt>,
) -> Result<Option<GameInt>, EngineFault> {
    let printed = face
        .map_or_else(
            || pack.default_face(definition),
            |face| pack.catalog().face(face),
        )
        .and_then(|face| face.loyalty.as_ref());
    if let Some(copied) = copied {
        return Ok(copied.loyalty);
    }
    // A spell of an X loyalty card enters with the announced number.
    match starting_loyalty(printed)? {
        Some(_) if is_x(printed) => Ok(Some(announced.unwrap_or(GameInt::ZERO))),
        other => Ok(other),
    }
}

fn is_x(printed: Option<&vizier_content_magic::NumberExpr>) -> bool {
    matches!(
        printed,
        Some(vizier_content_magic::NumberExpr::Variable(
            vizier_content_magic::NumberVariable::ChosenX
        ))
    )
}

pub(super) fn starting_loyalty(
    printed: Option<&vizier_content_magic::NumberExpr>,
) -> Result<Option<GameInt>, EngineFault> {
    // A card that was not cast has X zero (rules 107.3 and 306.5b).
    if is_x(printed) {
        return Ok(Some(GameInt::ZERO));
    }
    match printed {
        None => Ok(None),
        Some(vizier_content_magic::NumberExpr::Constant(value)) => Ok(Some(GameInt::new(*value))),
        Some(_) => Err(EngineFault::ProgramEvaluation),
    }
}
