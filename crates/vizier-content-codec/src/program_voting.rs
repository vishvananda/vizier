//! Additive encoding for the typed finite vote domain.
use super::{CodecError, Decoder, Encoder, unknown};
use vizier_rules::VoteDomain;
pub fn encode_domain<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    domain: &VoteDomain,
) -> Result<(), E> {
    match domain {
        VoteDomain::Objects => encoder.u8(1),
        VoteDomain::Colors(mask) => {
            encoder.u8(2);
            encoder.u8(*mask);
        }
        VoteDomain::Named(names) => {
            encoder.u8(3);
            encoder.len(names.len())?;
            for name in names {
                encoder.string(name)?;
            }
        }
    }
    Ok(())
}
pub fn decode_domain<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<VoteDomain, E> {
    let domain = match decoder.u8()? {
        1 => VoteDomain::Objects,
        2 => VoteDomain::Colors(decoder.u8()?),
        3 => VoteDomain::Named(decoder.vec(Decoder::string)?),
        tag => return Err(unknown("vote_domain", tag)),
    };
    if !domain.is_valid() {
        return Err(unknown("vote_domain", 0));
    }
    Ok(domain)
}
