use vizier_rules::OperationIr as Operation;
// Stable typed rule metadata and scalar-object collection construction.

use super::{CodecError, Decoder, Encoder, decode_register, encode_register, unknown};

pub(crate) fn encode<Q, A, C, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    operation: &Operation<Q, A, C>,
) -> Result<(), E> {
    let (tag, out, value) = match operation {
        Operation::ConstVoteDomain { out, value } => {
            encoder.u8(40);
            encode_register(encoder, *out)?;
            return super::voting::encode_domain(encoder, value);
        }
        Operation::ConstEntryValueDomain { out, value } => (36, out, value.tag()),
        Operation::ConstCapturedRule { out, value } => (37, out, value.tag()),
        Operation::ConstCombatMembership { out, value } => (38, out, value.tag()),
        Operation::AsObjectSet { out, input } => {
            encoder.u8(39);
            encode_register(encoder, *out)?;
            return encode_register(encoder, *input);
        }
        _ => unreachable!("typed rule operand"),
    };
    encoder.u8(tag);
    encode_register(encoder, *out)?;
    encoder.u8(value);
    Ok(())
}

pub(crate) fn decode<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    tag: u8,
) -> Result<Option<Operation<Q, A, C>>, E> {
    Ok(Some(match tag {
        40 => Operation::ConstVoteDomain {
            out: decode_register(decoder)?,
            value: super::voting::decode_domain(decoder)?,
        },
        36 => Operation::ConstEntryValueDomain {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::EntryValueKind::from_tag(tag)
                    .ok_or_else(|| unknown("entry_value_domain", tag))?
            },
        },
        37 => Operation::ConstCapturedRule {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::CapturedRuleKind::from_tag(tag)
                    .ok_or_else(|| unknown("captured_rule", tag))?
            },
        },
        38 => Operation::ConstCombatMembership {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::CombatMembershipKind::from_tag(tag)
                    .ok_or_else(|| unknown("combat_membership", tag))?
            },
        },
        39 => Operation::AsObjectSet {
            out: decode_register(decoder)?,
            input: decode_register(decoder)?,
        },
        _ => return Ok(None),
    }))
}
