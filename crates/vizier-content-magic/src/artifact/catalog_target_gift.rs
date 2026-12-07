//! Stable encoding for promise-dependent and opponent-controlled targets.
use super::{ArtifactError, Encoder, encode_ids};
pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &super::super::TargetPredicate,
) -> Result<bool, ArtifactError> {
    let (tag, types) = match predicate {
        super::super::TargetPredicate::GiftConditionalSpellTypes(types) => (72, types),
        super::super::TargetPredicate::OpponentPermanentTypes(types) => (74, types),
        _ => return Ok(false),
    };
    encoder.u8(tag);
    encode_ids(encoder, types)?;
    Ok(true)
}

pub(super) fn encode_zone_cards(
    encoder: &mut Encoder,
    zone: crate::AbilityZone,
    card_types: &[crate::CardTypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(9);
    encoder.u8(super::ability_zone_tag(zone));
    encode_ids(encoder, card_types)
}
