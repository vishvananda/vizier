use crate::program_tags::{
    capture_kind_tag, decode_capture_kind, decode_value_type, value_type_tag,
};
use crate::{CodecError, Decoder, Encoder, encode_vec};
use vizier_rules::{CaptureSpec, Register};
/// # Errors
/// Never fails today; the signature matches the other value encoders.
pub fn encode_capture<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    capture: CaptureSpec,
) -> Result<(), E> {
    encoder.reserve(0)?;
    encoder.u16(capture.tag);
    encoder.u8(capture_kind_tag(capture.kind));
    encoder.u8(value_type_tag(capture.value_type));
    Ok(())
}

/// # Errors
/// [`CodecError::UnknownTag`] or [`CodecError::Truncated`].
pub fn decode_capture<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<CaptureSpec, E> {
    Ok(CaptureSpec {
        tag: decoder.u16()?,
        kind: decode_capture_kind(decoder.u8()?)?,
        value_type: decode_value_type(decoder.u8()?)?,
    })
}

/// # Errors
/// Never fails today; the signature matches the other value encoders.
pub fn encode_register<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    register: Register,
) -> Result<(), E> {
    encoder.reserve(0)?;
    encoder.u16(register.index);
    encoder.u8(value_type_tag(register.value_type));
    Ok(())
}

/// # Errors
/// [`CodecError::UnknownTag`] or [`CodecError::Truncated`].
pub fn decode_register<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<Register, E> {
    Ok(Register::new(
        decoder.u16()?,
        decode_value_type(decoder.u8()?)?,
    ))
}

pub fn encode_registers<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    values: &[Register],
) -> Result<(), E> {
    encode_vec(encoder, values, |encoder, value| {
        encode_register(encoder, *value)
    })
}

pub fn decode_register_array<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<[Register; 3], E> {
    decoder
        .vec(decode_register)?
        .try_into()
        .map_err(|_| E::from(CodecError::InvalidReference))
}
