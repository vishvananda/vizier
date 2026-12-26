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
    starting_loyalty(printed)
}

pub(super) fn starting_loyalty(
    printed: Option<&vizier_content_magic::NumberExpr>,
) -> Result<Option<GameInt>, EngineFault> {
    match printed {
        None => Ok(None),
        Some(vizier_content_magic::NumberExpr::Constant(value)) => Ok(Some(GameInt::new(*value))),
        Some(_) => Err(EngineFault::ProgramEvaluation),
    }
}
