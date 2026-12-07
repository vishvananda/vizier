//! Game leaf codecs; structural instruction decoding is shared.
use crate::{CodecError, Decoder, Encoder};

/// A game-owned leaf of the program IR: a query, action or contribution kind
/// and its own tags. `E` is the game's artifact error type.
pub trait Leaf<E = CodecError>: Copy {
    fn encode(self, encoder: &mut Encoder<E>);
    /// # Errors
    /// The game's error for an unknown or malformed leaf.
    fn decode(decoder: &mut Decoder<'_, E>) -> Result<Self, E>;
}

/// Writes an action tag: one byte below 255, otherwise 255 and the `u16`.
pub fn encode_action_tag<E: From<CodecError>>(encoder: &mut Encoder<E>, tag: u16) {
    if tag < 255 {
        encoder.u8(tag.to_le_bytes()[0]);
    } else {
        encoder.u8(255);
        encoder.u16(tag);
    }
}

/// Reads an action tag written by [`encode_action_tag`].
///
/// # Errors
/// [`CodecError::InvalidReference`] for an escaped tag below 255, which has
/// a shorter encoding, or [`CodecError::Truncated`].
pub fn decode_action_tag<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<u16, E> {
    let first = decoder.u8()?;
    if first != 255 {
        return Ok(u16::from(first));
    }
    let tag = decoder.u16()?;
    if tag < 255 {
        return Err(CodecError::InvalidReference.into());
    }
    Ok(tag)
}
