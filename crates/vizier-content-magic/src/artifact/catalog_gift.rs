//! Opt-in gift metadata; catalogs without gift retain their existing encoding.

use super::{ArtifactError, Decoder, Encoder, FaceDefinition};

const MARKER: u32 = 0xCA7A_01AC;

pub(super) fn encode_header(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> bool {
    let present = faces.iter().any(|face| face.gift.is_some());
    if present {
        encoder.u32(MARKER);
    }
    present
}

pub(super) fn decode_header<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<(bool, &'a [u8]), ArtifactError> {
    if bytes.get(..4) == Some(MARKER.to_le_bytes().as_slice()) {
        decoder.u32()?;
        Ok((true, &bytes[4..]))
    } else {
        Ok((false, bytes))
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    faces: &crate::CatalogTable<FaceDefinition>,
) -> Result<(), ArtifactError> {
    super::encode_vec(encoder, faces, |encoder, face| {
        encoder.option(face.gift.as_ref(), |encoder, gift| {
            encoder.u8(gift.tag());
            Ok(())
        })
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    faces: &mut [FaceDefinition],
) -> Result<(), ArtifactError> {
    let gifts = decoder.vec(|decoder| {
        decoder.option(|decoder| {
            crate::GiftKind::from_tag(decoder.u8()?).ok_or(ArtifactError::InvalidReference)
        })
    })?;
    if gifts.len() != faces.len() || gifts.iter().all(Option::is_none) {
        return Err(ArtifactError::InvalidReference);
    }
    for (face, gift) in faces.iter_mut().zip(gifts) {
        face.gift = gift;
    }
    Ok(())
}
