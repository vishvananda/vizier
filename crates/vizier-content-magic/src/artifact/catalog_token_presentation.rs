use super::super::ArtifactError;
use super::super::codec::{Decoder, Encoder};
use super::ColorSet;
use crate::TokenDefinition;

pub(super) fn encode(
    encoder: &mut Encoder,
    tokens: &crate::CatalogTable<TokenDefinition>,
) -> Result<(), ArtifactError> {
    let transforming = tokens.iter().any(|token| token.transform_into.is_some());
    let color_order = tokens.iter().any(|token| token.printed_colors.len() > 1);
    if transforming
        || color_order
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
    if color_order || transforming {
        super::encode_vec(encoder, tokens, |encoder, token| {
            super::encode_vec(encoder, &token.printed_colors, |encoder, color| {
                encoder.u8(super::values::mana_color_tag(*color));
                Ok(())
            })
        })?;
    }
    super::token_transform::encode(encoder, tokens)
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
    super::token_transform::decode(decoder, tokens)
}
