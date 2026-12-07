use super::{ArtifactError, Encoder};
use crate::TargetPredicate;

pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &TargetPredicate,
) -> Result<bool, ArtifactError> {
    if let TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types) = predicate {
        encoder.u8(73);
        super::encode_ids(encoder, card_types)?;
        return Ok(true);
    }
    Ok(false)
}
