//! Stable stack-ability target encodings.
use super::{ArtifactError, Encoder, encode_ids};

pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &crate::TargetPredicate,
) -> Result<bool, ArtifactError> {
    match predicate {
        crate::TargetPredicate::ActivatedOrTriggeredAbility => encoder.u8(80),
        crate::TargetPredicate::ActivatedAbilityFromSourceTypes(types) => {
            encoder.u8(34);
            encode_ids(encoder, types)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
