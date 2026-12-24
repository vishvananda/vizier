//! Stable stack-ability target encodings.
use super::{ArtifactError, Decoder, Encoder, decode_ids, encode_ids};

pub(super) const TAG: u8 = 99;

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<crate::TargetPredicate, ArtifactError> {
    let kinds =
        crate::StackKinds::from_bits(decoder.u8()?).ok_or(ArtifactError::InvalidReference)?;
    let spell_types = decode_ids(decoder)?;
    let sole = match decoder.u8()? {
        0 => None,
        tag => Some(crate::SoleTarget::from_tag(tag).ok_or(ArtifactError::InvalidReference)?),
    };
    let controller = match decoder.u8()? {
        0 => None,
        tag => Some(crate::StackController::from_tag(tag).ok_or(ArtifactError::InvalidReference)?),
    };
    let source_types = decode_ids(decoder)?;
    let matching = match decoder.u8()? {
        0 => None,
        1 => Some(crate::SelectionPredicateDefinition {
            predicate: vizier_content_codec::decode_predicate(decoder)?,
            inputs: super::decode_target_inputs(decoder)?,
        }),
        _ => return Err(ArtifactError::InvalidReference),
    };
    let filter = crate::StackObjectTarget {
        kinds,
        spell_types,
        sole,
        controller,
        source_types,
        matching,
    };
    if !filter.is_valid() {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(crate::TargetPredicate::StackObject(filter))
}

pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &crate::TargetPredicate,
) -> Result<bool, ArtifactError> {
    match predicate {
        crate::TargetPredicate::ActivatedOrTriggeredAbility => encoder.u8(80),
        crate::TargetPredicate::StackObject(filter) => {
            if !filter.is_valid() {
                return Err(ArtifactError::InvalidReference);
            }
            encoder.u8(TAG);
            encoder.u8(filter.kinds.bits());
            encode_ids(encoder, &filter.spell_types)?;
            encoder.u8(filter.sole.map_or(0, crate::SoleTarget::tag));
            encoder.u8(filter.controller.map_or(0, crate::StackController::tag));
            encode_ids(encoder, &filter.source_types)?;
            match &filter.matching {
                None => encoder.u8(0),
                Some(matching) => {
                    encoder.u8(1);
                    vizier_content_codec::encode_predicate(encoder, &matching.predicate)?;
                    super::encode_target_inputs(encoder, &matching.inputs)?;
                }
            }
        }
        crate::TargetPredicate::ActivatedAbilityFromSourceTypes(types) => {
            encoder.u8(34);
            encode_ids(encoder, types)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
