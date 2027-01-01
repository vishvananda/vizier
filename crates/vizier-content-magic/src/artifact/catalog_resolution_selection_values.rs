fn encode_resolution_selection(
    encoder: &mut Encoder,
    selection: &crate::ResolutionPermanentSelectionDefinition,
    keywords: bool,
    subtypes: bool,
) -> Result<(), ArtifactError> {
    encode_ids(encoder, &selection.card_types)?;
    if subtypes {
        encode_ids(encoder, &selection.required_subtypes)?;
    } else if !selection.required_subtypes.is_empty() {
        return Err(ArtifactError::InvalidReference);
    }
    encoder.option(selection.color.as_ref(), |encoder, color| {
        encoder.u8(mana_color_tag(*color));
        Ok(())
    })?;
    encoder.option(selection.tapped.as_ref(), |encoder, tapped| {
        encoder.bool(*tapped);
        Ok(())
    })?;
    if keywords {
        encode_ids(encoder, &selection.excluded_keywords)?;
    } else if !selection.excluded_keywords.is_empty() {
        return Err(ArtifactError::InvalidReference);
    }
    encoder.option(selection.controller.as_ref(), |encoder, player| {
        encode_trigger_player(encoder, *player);
        Ok(())
    })?;
    encoder.option(selection.creator.as_ref(), |encoder, creator| {
        match creator {
            crate::ResolutionObjectDefinition::Source => encoder.u8(1),
            crate::ResolutionObjectDefinition::TargetGroup(group) => {
                encoder.u8(2);
                encoder.u16(*group);
            }
        }
        Ok(())
    })?;
    Ok(())
}

fn decode_resolution_selection(
    decoder: &mut Decoder<'_>,
    keywords: bool,
    subtypes: bool,
) -> Result<crate::ResolutionPermanentSelectionDefinition, ArtifactError> {
    Ok(crate::ResolutionPermanentSelectionDefinition {
        card_types: decode_ids(decoder)?,
        required_subtypes: if subtypes {
            decode_ids(decoder)?
        } else {
            Vec::new()
        },
        color: decoder.option(|decoder| decode_mana_color(decoder.u8()?))?,
        tapped: decoder.option(Decoder::bool)?,
        excluded_keywords: if keywords {
            decode_ids(decoder)?
        } else {
            Vec::new()
        },
        controller: decoder.option(decode_trigger_player)?,
        creator: decoder.option(|decoder| match decoder.u8()? {
            1 => Ok(crate::ResolutionObjectDefinition::Source),
            2 => Ok(crate::ResolutionObjectDefinition::TargetGroup(
                decoder.u16()?,
            )),
            tag => Err(unknown("resolution selection creator", tag)),
        })?,
        // Only the payment tags that carry a predicate fill this.
        object: None,
    })
}

pub(super) fn encode_selection_predicate(
    encoder: &mut Encoder,
    object: &crate::SelectionPredicateDefinition,
) -> Result<(), ArtifactError> {
    vizier_content_codec::encode_predicate(encoder, &object.predicate)?;
    encoder.len(object.inputs.len())?;
    for input in &object.inputs {
        match input {
            crate::TargetPredicateInput::Source => encoder.u8(3),
            crate::TargetPredicateInput::Controller => encoder.u8(1),
            crate::TargetPredicateInput::Subtype(subtype) => {
                encoder.u8(2);
                encode_id(encoder, *subtype);
            }
            crate::TargetPredicateInput::Counted { program, register } => {
                encoder.u8(5);
                encode_id(encoder, *program);
                encoder.u32(u32::from(*register));
            }
            // A cost names the X that its payer announced.
            crate::TargetPredicateInput::ChosenX => encoder.u8(4),
            // A selection is made while its ability resolves.
            crate::TargetPredicateInput::EventPlayer
            | crate::TargetPredicateInput::SourceSuccessor
            | crate::TargetPredicateInput::EventSuccessor
            | crate::TargetPredicateInput::DefendingPlayer
            | crate::TargetPredicateInput::ActivePlayer
            | crate::TargetPredicateInput::EventObject(_)
            | crate::TargetPredicateInput::ControllerGraveyardSize
            | crate::TargetPredicateInput::SourceTimesKicked
            | crate::TargetPredicateInput::ScaledX { .. }
            | crate::TargetPredicateInput::EventAmount => {
                return Err(ArtifactError::InvalidReference);
            }
        }
    }
    Ok(())
}

pub(super) fn decode_selection_predicate(
    decoder: &mut Decoder<'_>,
) -> Result<crate::SelectionPredicateDefinition, ArtifactError> {
    Ok(crate::SelectionPredicateDefinition {
        predicate: vizier_content_codec::decode_predicate(decoder)?,
        inputs: decoder.vec(|decoder| match decoder.u8()? {
            1 => Ok(crate::TargetPredicateInput::Controller),
            3 => Ok(crate::TargetPredicateInput::Source),
            4 => Ok(crate::TargetPredicateInput::ChosenX),
            2 => Ok(crate::TargetPredicateInput::Subtype(decode_id(decoder)?)),
            5 => Ok(crate::TargetPredicateInput::Counted {
                program: decode_id(decoder)?,
                register: u16::try_from(decoder.u32()?)
                    .map_err(|_| ArtifactError::InvalidReference)?,
            }),
            tag => Err(unknown("resolution selection predicate input", tag)),
        })?,
    })
}

fn encode_mana_colors(encoder: &mut Encoder, colors: &[ManaColor]) -> Result<(), ArtifactError> {
    encoder.len(colors.len())?;
    for color in colors {
        encoder.u8(mana_color_tag(*color));
    }
    Ok(())
}

fn decode_mana_colors(decoder: &mut Decoder<'_>) -> Result<Vec<ManaColor>, ArtifactError> {
    decoder.vec(|decoder| decode_mana_color(decoder.u8()?))
}
