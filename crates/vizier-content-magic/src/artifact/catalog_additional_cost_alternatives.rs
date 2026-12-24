//! The alternatives of one cost: at most one per kind of choice.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::values::{
    decode_selection_predicate, decode_target_predicate, encode_selection_predicate,
    encode_target_predicate,
};
use super::{AdditionalCostDefinition, ArtifactError};
use crate::artifact::codec::{Decoder, Encoder};
use crate::{DiscardAlternative, ObjectlessAlternative, PermanentAlternative};

pub(super) fn encode(
    encoder: &mut Encoder,
    permanent: Option<&PermanentAlternative>,
    discard: Option<&DiscardAlternative>,
    otherwise: Option<&ObjectlessAlternative>,
) -> Result<(), ArtifactError> {
    encoder.u8(54);
    match permanent {
        None => encoder.u8(0),
        Some(PermanentAlternative::Sacrifice(predicate)) => {
            encoder.u8(1);
            encode_target_predicate(encoder, predicate)?;
        }
        Some(PermanentAlternative::Tap(predicate)) => {
            encoder.u8(2);
            encode_target_predicate(encoder, predicate)?;
        }
        Some(PermanentAlternative::Blight(amount)) => {
            encoder.u8(3);
            encoder.u16(*amount);
        }
    }
    encoder.bool(discard.is_some());
    if let Some(discard) = discard {
        encoder.bool(discard.object.is_some());
        if let Some(object) = &discard.object {
            encode_selection_predicate(encoder, object)?;
        }
    }
    match otherwise {
        None => encoder.u8(0),
        Some(ObjectlessAlternative::Mana(mana)) => {
            encoder.u8(1);
            super::super::encode_cost(encoder, mana)?;
        }
        Some(ObjectlessAlternative::Life(amount)) => {
            encoder.u8(2);
            encoder.u16(*amount);
        }
    }
    Ok(())
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<AdditionalCostDefinition, ArtifactError> {
    let permanent = match decoder.u8()? {
        0 => None,
        1 => Some(PermanentAlternative::Sacrifice(decode_target_predicate(
            decoder,
        )?)),
        2 => Some(PermanentAlternative::Tap(decode_target_predicate(decoder)?)),
        3 => Some(PermanentAlternative::Blight(decoder.u16()?)),
        tag => return Err(super::super::unknown("permanent alternative", tag)),
    };
    let discard = if decoder.bool()? {
        let object = if decoder.bool()? {
            Some(decode_selection_predicate(decoder)?)
        } else {
            None
        };
        Some(DiscardAlternative { object })
    } else {
        None
    };
    let otherwise = match decoder.u8()? {
        0 => None,
        1 => Some(ObjectlessAlternative::Mana(super::super::decode_cost(
            decoder,
        )?)),
        2 => Some(ObjectlessAlternative::Life(decoder.u16()?)),
        tag => return Err(super::super::unknown("objectless alternative", tag)),
    };
    Ok(AdditionalCostDefinition::Alternatives {
        permanent,
        discard,
        otherwise,
    })
}
