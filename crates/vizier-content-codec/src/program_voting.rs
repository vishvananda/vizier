//! Additive encoding for the typed finite vote domain.
use super::{CodecError, Decoder, Encoder, unknown};
use vizier_rules::VoteDomain;
pub fn encode_domain<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    domain: &VoteDomain,
) -> Result<(), E> {
    match domain {
        VoteDomain::Objects => encoder.u8(1),
        VoteDomain::SecretObjects { up_to_one } => {
            encoder.u8(7);
            encoder.u8(u8::from(*up_to_one));
        }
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
        VoteDomain::Secret {
            names,
            opponents_only,
        } => {
            encoder.u8(4);
            encoder.u8(u8::from(*opponents_only));
            encoder.len(names.len())?;
            for name in names {
                encoder.string(name)?;
            }
        }
        VoteDomain::Number {
            lowest,
            highest,
            opponents_only,
        } => {
            encoder.u8(5);
            encoder.u8(*lowest);
            encoder.u8(*highest);
            encoder.u8(u8::from(*opponents_only));
        }
        VoteDomain::Players { others_only } => {
            encoder.u8(6);
            encoder.u8(u8::from(*others_only));
        }
    }
    Ok(())
}
pub fn decode_domain<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<VoteDomain, E> {
    let domain = match decoder.u8()? {
        1 => VoteDomain::Objects,
        7 => VoteDomain::SecretObjects {
            up_to_one: match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown("vote_domain.up_to_one", tag)),
            },
        },
        2 => VoteDomain::Colors(decoder.u8()?),
        3 => VoteDomain::Named(decoder.vec(Decoder::string)?),
        5 => VoteDomain::Number {
            lowest: decoder.u8()?,
            highest: decoder.u8()?,
            opponents_only: match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown("vote_domain.opponents_only", tag)),
            },
        },
        6 => VoteDomain::Players {
            others_only: match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown("vote_domain.others_only", tag)),
            },
        },
        4 => {
            let opponents_only = match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown("vote_domain.opponents_only", tag)),
            };
            VoteDomain::Secret {
                names: decoder.vec(Decoder::string)?,
                opponents_only,
            }
        }
        tag => return Err(unknown("vote_domain", tag)),
    };
    if !domain.is_valid() {
        return Err(unknown("vote_domain", 0));
    }
    Ok(domain)
}
