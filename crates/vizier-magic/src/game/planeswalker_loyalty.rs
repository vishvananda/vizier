use super::EngineFault;
use crate::CardPack;
use crate::state::{CopiableValues, GameInt};
use vizier_content_magic::CardDefId;

pub(super) fn initial_loyalty(
    pack: &CardPack,
    definition: CardDefId,
    copied: Option<&CopiableValues>,
) -> Result<Option<GameInt>, EngineFault> {
    let printed = pack
        .default_face(definition)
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
