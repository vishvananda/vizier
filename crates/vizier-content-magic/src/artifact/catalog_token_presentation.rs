use super::super::ArtifactError;
use super::super::codec::{Decoder, Encoder};
use super::ColorSet;
use crate::TokenDefinition;

/// A whole catalog omits the color order when every token has at most one
/// color. The rows of a release part keep each order as it is: a part holds a
/// subset of the tokens, so the same row must not depend on the others.
pub(super) fn encode(
    encoder: &mut Encoder,
    tokens: &crate::CatalogTable<TokenDefinition>,
    part_rows: bool,
) -> Result<(), ArtifactError> {
    let transforming = tokens.iter().any(|token| token.transform_into.is_some());
    let stored = usize::from(!part_rows);
    let color_order = tokens
        .iter()
        .any(|token| token.printed_colors.len() > stored);
    let loyalty = tokens.iter().any(|token| token.loyalty.is_some());
    // A later tail section requires every earlier one.
    let changes = loyalty || tokens.iter().any(|token| !token.copy_changes.is_empty());
    if transforming
        || color_order
        || changes
        || tokens
            .iter()
            .any(|token| token.abilities_as_sentence || token.self_reference_is_creature)
    {
        super::encode_vec(encoder, tokens, |encoder, token| {
            encoder.bool(token.abilities_as_sentence);
            encoder.bool(token.self_reference_is_creature);
            Ok(())
        })?;
    }
    if color_order || transforming || changes {
        super::encode_vec(encoder, tokens, |encoder, token| {
            super::encode_vec(encoder, &token.printed_colors, |encoder, color| {
                encoder.u8(super::values::mana_color_tag(*color));
                Ok(())
            })
        })?;
    }
    super::token_transform::encode(encoder, tokens, changes)?;
    if changes {
        super::encode_vec(encoder, tokens, |encoder, token| {
            super::encode_vec(encoder, &token.copy_changes, |encoder, change| {
                encoder.u8(change.tag());
                Ok(())
            })
        })?;
    }
    if loyalty {
        super::encode_vec(encoder, tokens, |encoder, token| {
            super::encode_option_number(encoder, token.loyalty.as_ref())
        })?;
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    tokens: &mut [TokenDefinition],
) -> Result<(), ArtifactError> {
    let presentation = if decoder.remaining() == 0 {
        vec![(false, false); tokens.len()]
    } else {
        decoder.vec(|decoder| Ok((decoder.bool()?, decoder.bool()?)))?
    };
    if presentation.len() != tokens.len() {
        return Err(ArtifactError::InvalidReference);
    }
    for (token, (abilities_as_sentence, self_reference_is_creature)) in
        tokens.iter_mut().zip(presentation)
    {
        token.abilities_as_sentence = abilities_as_sentence;
        token.self_reference_is_creature = self_reference_is_creature;
    }
    if decoder.remaining() != 0 {
        let printed_colors: Vec<Vec<crate::ManaColor>> = decoder.vec(|decoder| {
            decoder.vec(|decoder| super::values::decode_mana_color(decoder.u8()?))
        })?;
        if printed_colors.len() != tokens.len() {
            return Err(ArtifactError::InvalidReference);
        }
        for (token, colors) in tokens.iter_mut().zip(printed_colors) {
            if !colors.is_empty() {
                super::validation::validate_distinct_colors(&colors)?;
                let mut color_set = ColorSet::default();
                for color in &colors {
                    color_set.insert(*color);
                }
                if color_set != token.colors {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            token.printed_colors = colors;
        }
    }
    super::token_transform::decode(decoder, tokens)?;
    if decoder.remaining() != 0 {
        let changes = decoder.vec(|decoder| {
            decoder.vec(|decoder| {
                crate::token_copy_program::CopyChange::from_tag(decoder.u8()?)
                    .ok_or(ArtifactError::InvalidReference)
            })
        })?;
        if changes.len() != tokens.len() {
            return Err(ArtifactError::InvalidReference);
        }
        for (token, changes) in tokens.iter_mut().zip(changes) {
            // One canonical order, without repeats.
            if !changes.windows(2).all(|pair| pair[0] < pair[1]) {
                return Err(ArtifactError::InvalidReference);
            }
            token.copy_changes = changes;
        }
    }
    if decoder.remaining() != 0 {
        let loyalty = decoder.vec(super::decode_option_number)?;
        if loyalty.len() != tokens.len() {
            return Err(ArtifactError::InvalidReference);
        }
        for (token, loyalty) in tokens.iter_mut().zip(loyalty) {
            token.loyalty = loyalty;
        }
    }
    Ok(())
}
