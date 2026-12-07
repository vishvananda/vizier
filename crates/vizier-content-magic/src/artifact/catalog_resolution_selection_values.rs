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
