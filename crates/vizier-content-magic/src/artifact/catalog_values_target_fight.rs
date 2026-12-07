use super::{ArtifactError, Encoder};
use crate::TargetPredicate;

pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &TargetPredicate,
) -> Result<bool, ArtifactError> {
    match predicate {
        TargetPredicate::PermanentTypesMatchingTarget {
            target_group,
            matching_types,
        } => {
            encoder.u8(62);
            encoder.u16(*target_group);
            super::encode_ids(encoder, matching_types)?;
        }
        TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group } => {
            encoder.u8(69);
            encoder.u16(*target_group);
        }
        TargetPredicate::PermanentOtherThanTarget { target_group } => {
            encoder.u8(91);
            encoder.u16(*target_group);
        }
        TargetPredicate::PermanentTypesOtherThanTarget {
            target_group,
            card_types,
        } => {
            encoder.u8(92);
            encoder.u16(*target_group);
            super::encode_ids(encoder, card_types)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
