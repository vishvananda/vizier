use super::super::ArtifactError;
use super::super::codec::{Decoder, Encoder};
use super::tags::{decode_mana_kind, mana_kind_tag};
use crate::{ManaKind, ManaKindSet};

/// Distinguishes the extended form from the six single mana-kind tags. One
/// admitted kind with no life-gain bound keeps the single byte this field
/// always encoded; every other shape sets this bit and carries the set's
/// six-bit form followed by an optional life-gain bound.
const EXTENDED_TAG: u8 = 0x40;

pub(super) fn encode(
    encoder: &mut Encoder,
    kinds: Option<ManaKindSet>,
    life_gain_bound: Option<ManaKind>,
) -> Result<(), ArtifactError> {
    encoder.option(kinds.as_ref(), |encoder, kinds| {
        if let (Some(kind), None) = (kinds.single_kind(), life_gain_bound) {
            encoder.u8(mana_kind_tag(kind));
            return Ok(());
        }
        encoder.u8(EXTENDED_TAG | kinds.bits());
        encoder.option(life_gain_bound.as_ref(), |encoder, kind| {
            encoder.u8(mana_kind_tag(*kind));
            Ok(())
        })
    })
}

/// Decodes the requirement and writes out the life-gain bound it carries.
pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    life_gain_bound: &mut Option<ManaKind>,
) -> Result<Option<ManaKindSet>, ArtifactError> {
    decoder.option(|decoder| {
        let tag = decoder.u8()?;
        if tag & EXTENDED_TAG == 0 {
            return decode_mana_kind(tag)
                .map(ManaKindSet::singleton)
                .map_err(|_| ArtifactError::InvalidReference);
        }
        let kinds = ManaKindSet::from_bits(tag & !EXTENDED_TAG)
            .map_err(|_| ArtifactError::InvalidReference)?;
        *life_gain_bound = decoder.option(|decoder| {
            decode_mana_kind(decoder.u8()?).map_err(|_| ArtifactError::InvalidReference)
        })?;
        // A requirement admits at least one kind and has exactly one encoding:
        // a single kind without a bound never uses the extended form.
        if kinds.is_empty() || (kinds.single_kind().is_some() && life_gain_bound.is_none()) {
            return Err(ArtifactError::InvalidReference);
        }
        Ok(kinds)
    })
}
