use crate::{CodecError, Decoder, Encoder, program_leaf::Leaf, program_tags::unknown};
use std::collections::BTreeSet;
use vizier_rules::{CapabilityIr as Capability, ProgramAction};
/// # Errors
/// [`CodecError::Capacity`] for an oversized set.
pub fn encode_capabilities<A: ProgramAction + Leaf<E>, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    capabilities: &BTreeSet<Capability<A>>,
) -> Result<(), E> {
    encoder.len(capabilities.len())?;
    for value in capabilities {
        encode_capability(encoder, *value);
    }
    Ok(())
}

/// # Errors
/// [`CodecError::InvalidReference`] for a repeated capability, or an
/// invalid capability.
pub fn decode_capabilities<A: ProgramAction + Leaf<E>, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<BTreeSet<Capability<A>>, E> {
    let values = decoder.vec(decode_capability)?;
    let result: BTreeSet<_> = values.iter().copied().collect();
    if result.len() != values.len() {
        return Err(E::from(CodecError::InvalidReference));
    }
    Ok(result)
}

pub fn encode_capability<A: ProgramAction + Leaf<E>, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    capability: Capability<A>,
) {
    match capability {
        Capability::TargetValidation => encoder.u8(1),
        Capability::DamageProposal => encoder.u8(2),
        Capability::LifeChangeProposal => encoder.u8(3),
        Capability::DamagePrevention => encoder.u8(4),
        Capability::ControllerQuery => encoder.u8(5),
        Capability::CandidateSelection => encoder.u8(6),
        Capability::CostCalculation => encoder.u8(7),
        Capability::CostPayment => encoder.u8(8),
        Capability::PlayerDecision => encoder.u8(9),
        Capability::ZoneMoveProposal => encoder.u8(11),
        Capability::DrawProposal => encoder.u8(12),
        Capability::CounterChangeProposal => encoder.u8(13),
        Capability::CreateTokenProposal => encoder.u8(14),
        Capability::OwnerQuery => encoder.u8(16),
        Capability::RegionQuery => encoder.u8(17),
        Capability::StateQuery => encoder.u8(18),
        Capability::DiscardProposal => encoder.u8(19),
        Capability::TapStateProposal => encoder.u8(20),
        Capability::Subgames => encoder.u8(21),
        Capability::RevealProposal => encoder.u8(22),
        Capability::ChoiceRecordProposal => encoder.u8(23),
        Capability::CoreAction(kind) => {
            encoder.u8(15);
            kind.encode(encoder);
        }
        Capability::NativeMechanic(operation_id) => {
            encoder.u8(10);
            encoder.u32(operation_id);
        }
    }
}

/// # Errors
/// [`CodecError::UnknownTag`], or the action leaf's error.
pub fn decode_capability<A: ProgramAction + Leaf<E>, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Capability<A>, E> {
    Ok(match decoder.u8()? {
        1 => Capability::TargetValidation,
        2 => Capability::DamageProposal,
        3 => Capability::LifeChangeProposal,
        4 => Capability::DamagePrevention,
        5 => Capability::ControllerQuery,
        6 => Capability::CandidateSelection,
        7 => Capability::CostCalculation,
        8 => Capability::CostPayment,
        9 => Capability::PlayerDecision,
        10 => Capability::NativeMechanic(decoder.u32()?),
        11 => Capability::ZoneMoveProposal,
        12 => Capability::DrawProposal,
        13 => Capability::CounterChangeProposal,
        14 => Capability::CreateTokenProposal,
        15 => Capability::CoreAction(A::decode(decoder)?),
        16 => Capability::OwnerQuery,
        17 => Capability::RegionQuery,
        18 => Capability::StateQuery,
        19 => Capability::DiscardProposal,
        20 => Capability::TapStateProposal,
        21 => Capability::Subgames,
        22 => Capability::RevealProposal,
        23 => Capability::ChoiceRecordProposal,
        tag => return Err(unknown("capability", tag)),
    })
}
