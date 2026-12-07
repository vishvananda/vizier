//! Stable additive tag for an optional-cost-dependent numeric target.
use super::{ArtifactError, Encoder};

pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &crate::TargetPredicate,
) -> Result<bool, ArtifactError> {
    let crate::TargetPredicate::TeamworkConditionalManaValue { types, maximum } = predicate else {
        return Ok(false);
    };
    encoder.u8(77);
    super::encode_ids(encoder, types)?;
    encoder.i64(*maximum);
    Ok(true)
}
