use super::{ArtifactError, Decoder, Encoder, decode_ids, encode_ids};

pub(super) fn encode_spell_characteristics(
    encoder: &mut Encoder,
    predicate: &crate::TargetPredicate,
) -> Result<(), ArtifactError> {
    let crate::TargetPredicate::SpellCharacteristics {
        required_types,
        controller,
        excluding_abilities_from_other_sources,
    } = predicate
    else {
        unreachable!("called only for spell-characteristics targets");
    };
    let name = excluding_abilities_from_other_sources.and_then(|source| source.name);
    encoder.u8(if name.is_some() { 90 } else { 30 });
    encode_ids(encoder, required_types)?;
    super::super::target_controller::encode(encoder, *controller);
    if name.is_none() {
        encoder.bool(excluding_abilities_from_other_sources.is_some());
    }
    if let Some(source) = excluding_abilities_from_other_sources {
        encoder.u32(source.card_type.index());
    }
    if let Some(name) = name {
        encoder.u32(name.index());
    }
    Ok(())
}

pub(super) fn decode_spell_characteristics(
    decoder: &mut Decoder<'_>,
    has_fixed_name: bool,
) -> Result<crate::TargetPredicate, ArtifactError> {
    let required_types = decode_ids(decoder)?;
    let controller = super::super::target_controller::decode(decoder)?;
    let excluding_abilities_from_other_sources = if has_fixed_name || decoder.bool()? {
        let card_type = crate::CardTypeId::from_index(decoder.u32()?);
        let name = has_fixed_name
            .then(|| decoder.u32().map(crate::CardNameId::from_index))
            .transpose()?;
        Some(crate::TargetingAbilitySource { card_type, name })
    } else {
        None
    };
    Ok(crate::TargetPredicate::SpellCharacteristics {
        required_types,
        controller,
        excluding_abilities_from_other_sources,
    })
}

fn encode_attached_to_types(
    encoder: &mut Encoder,
    required_subtypes: &[crate::SubtypeId],
    attached_to_types: &[crate::CardTypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(29);
    encode_ids(encoder, required_subtypes)?;
    encode_ids(encoder, attached_to_types)
}

pub(super) fn decode_attached_to_types(
    decoder: &mut Decoder<'_>,
) -> Result<crate::TargetPredicate, ArtifactError> {
    Ok(crate::TargetPredicate::PermanentAttachedToTypes {
        required_subtypes: decode_ids(decoder)?,
        attached_to_types: decode_ids(decoder)?,
    })
}

fn encode_attached_to_types_by_controller(
    encoder: &mut Encoder,
    required_subtypes: &[crate::SubtypeId],
    attached_to_types: &[crate::CardTypeId],
    controller: crate::TargetControllerRelation,
) -> Result<(), ArtifactError> {
    encoder.u8(53);
    encode_ids(encoder, required_subtypes)?;
    encode_ids(encoder, attached_to_types)?;
    super::super::target_controller::encode(encoder, controller);
    Ok(())
}

pub(super) fn encode_attachment_predicate(
    encoder: &mut Encoder,
    predicate: &crate::TargetPredicate,
) -> Result<(), ArtifactError> {
    match predicate {
        crate::TargetPredicate::PermanentAttachedToTypes {
            required_subtypes,
            attached_to_types,
        } => encode_attached_to_types(encoder, required_subtypes, attached_to_types),
        crate::TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types,
            controller,
        } => encode_attached_to_types_by_controller(
            encoder,
            required_subtypes,
            attached_to_types,
            *controller,
        ),
        _ => unreachable!("called only for attachment target predicates"),
    }
}

pub(super) fn decode_attached_to_types_by_controller(
    decoder: &mut Decoder<'_>,
) -> Result<crate::TargetPredicate, ArtifactError> {
    Ok(
        crate::TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes: decode_ids(decoder)?,
            attached_to_types: decode_ids(decoder)?,
            controller: super::super::target_controller::decode(decoder)?,
        },
    )
}

/// Encode the combined type and subtype restriction without changing its tag.
pub(super) fn encode_spell_targeting_permanent(
    encoder: &mut Encoder,
    card_types: &[crate::CardTypeId],
    subtypes: &[crate::SubtypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(61);
    encode_ids(encoder, card_types)?;
    encode_ids(encoder, subtypes)
}
