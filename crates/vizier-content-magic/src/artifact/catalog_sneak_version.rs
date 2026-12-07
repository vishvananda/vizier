//! Sneak extends the catalog without changing legacy pack layouts.
use super::{ArtifactError, Decoder, DefinitionCatalog, Encoder, static_selector_version};
const MARKER: u32 = 0xCA7A_01A9;
type EncodedFlags = (bool, bool, bool, bool, bool, bool, bool, bool, bool, bool);
type DecodedFlags = (
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
);

pub(super) fn encode_marker(encoder: &mut Encoder, catalog: &DefinitionCatalog) -> EncodedFlags {
    let sneak = catalog.faces.iter().any(|face| face.sneak_cost.is_some());
    if sneak {
        encoder.u32(MARKER);
    }
    let f = static_selector_version::encode_marker(encoder, catalog);
    (f.0, f.1, f.2, f.3, f.4, f.5, f.6, f.7, f.8, sneak)
}

pub(super) fn decode_marker<'a>(
    decoder: &mut Decoder<'a>,
    bytes: &'a [u8],
) -> Result<DecodedFlags, ArtifactError> {
    let sneak = bytes.get(..4) == Some(&MARKER.to_le_bytes());
    let bytes = if sneak {
        decoder.u32()?;
        &bytes[4..]
    } else {
        bytes
    };
    let f = static_selector_version::decode_marker(decoder, bytes)?;
    Ok((f.0, f.1, f.2, f.3, f.4, f.5, f.6, f.7, f.8, f.9, sneak))
}
