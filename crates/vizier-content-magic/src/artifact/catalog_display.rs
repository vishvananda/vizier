//! Display templates of ability definitions.
//!
//! The codec carries the tokens a template built from Oracle source text
//! uses. An encoder refuses any other token, so a template the codec cannot
//! carry fails the pack build. A display word must spell its value in its
//! form, so a pack cannot print one word and substitute another.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::ArtifactError;
use super::super::codec::{Decoder, Encoder};
use super::super::program_tags::unknown;
use super::values::{decode_mana_color, mana_color_tag};
use super::{decode_id, decode_mana_symbol, encode_id, encode_mana_symbol, encode_vec, require_id};
use crate::{
    BasicLandType, DefinitionCatalog, DisplayTemplate, DisplayWord, DisplayWordForm,
    DisplayWordValue, RulesTextToken,
};

const TEXT: u8 = 1;
const MANA_SYMBOL: u8 = 2;
const TAP: u8 = 3;
const UNTAP: u8 = 4;
const CARD_NAME: u8 = 5;
const SHORT_CARD_NAME: u8 = 6;
const WORD: u8 = 7;

const COLOR_WORD: u8 = 1;
const SUBTYPE_WORD: u8 = 2;

pub(super) fn encode(
    encoder: &mut Encoder,
    display: Option<&DisplayTemplate>,
) -> Result<(), ArtifactError> {
    encoder.option(display, |encoder, template| {
        encode_vec(encoder, &template.tokens, encode_token)
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<Option<Box<DisplayTemplate>>, ArtifactError> {
    decoder.option(|decoder| {
        Ok(Box::new(DisplayTemplate {
            tokens: decoder.vec(decode_token)?,
        }))
    })
}

/// Requires every card name and subtype a template prints to be a registry
/// entry, and every word to spell its value.
pub(super) fn validate(
    catalog: &DefinitionCatalog,
    display: Option<&DisplayTemplate>,
) -> Result<(), ArtifactError> {
    let names = catalog.registries.card_names.entries().len();
    for token in display.into_iter().flat_map(|template| &template.tokens) {
        match token {
            RulesTextToken::CardName(id) | RulesTextToken::ShortCardName(id) => {
                require_id(*id, names)?;
            }
            RulesTextToken::Word(word) => validate_word(catalog, word)?,
            RulesTextToken::Text(_)
            | RulesTextToken::ManaSymbol(_)
            | RulesTextToken::TapSymbol
            | RulesTextToken::UntapSymbol
            | RulesTextToken::Number(_)
            | RulesTextToken::LiteralCardName(_)
            | RulesTextToken::Keyword(..)
            | RulesTextToken::CardType(..)
            | RulesTextToken::Subtype(..)
            | RulesTextToken::Color(..)
            | RulesTextToken::Zone(_)
            | RulesTextToken::PlayerReference(..)
            | RulesTextToken::Counter(_) => {}
        }
    }
    Ok(())
}

/// A word's text is its value's spelling in its form. A creature type has
/// no runtime substitution, so its singular is the registry spelling and
/// any other form is the printed text.
fn validate_word(catalog: &DefinitionCatalog, word: &DisplayWord) -> Result<(), ArtifactError> {
    let spelling = match word.value {
        DisplayWordValue::Color(color) => crate::color_spelling(color, word.form),
        DisplayWordValue::Subtype(id) => {
            require_id(id, catalog.registries.subtypes.entries().len())?;
            let name = catalog
                .registries
                .subtypes
                .get(id)
                .ok_or(ArtifactError::InvalidReference)?
                .external_id
                .as_str();
            match BasicLandType::ALL
                .into_iter()
                .find(|land| land.oracle_name() == name)
            {
                Some(land) => crate::basic_land_type_spelling(land, word.form),
                None if word.form == DisplayWordForm::Singular => Some(name.to_owned()),
                None => Some(word.text.clone()),
            }
        }
    };
    let matches = spelling.is_some_and(|spelling| {
        let mut printed = word.text.chars();
        let mut expected = spelling.chars();
        printed
            .next()
            .zip(expected.next())
            .is_some_and(|(printed, expected)| printed.to_lowercase().eq(expected.to_lowercase()))
            && printed.eq(expected)
    });
    if matches {
        Ok(())
    } else {
        Err(ArtifactError::InvalidReference)
    }
}

fn encode_token(encoder: &mut Encoder, token: &RulesTextToken) -> Result<(), ArtifactError> {
    match token {
        RulesTextToken::Text(text) => {
            encoder.u8(TEXT);
            encoder.string(text)
        }
        RulesTextToken::ManaSymbol(symbol) => {
            encoder.u8(MANA_SYMBOL);
            encode_mana_symbol(encoder, symbol)
        }
        RulesTextToken::TapSymbol => {
            encoder.u8(TAP);
            Ok(())
        }
        RulesTextToken::UntapSymbol => {
            encoder.u8(UNTAP);
            Ok(())
        }
        RulesTextToken::CardName(id) => {
            encoder.u8(CARD_NAME);
            encode_id(encoder, *id);
            Ok(())
        }
        RulesTextToken::ShortCardName(id) => {
            encoder.u8(SHORT_CARD_NAME);
            encode_id(encoder, *id);
            Ok(())
        }
        RulesTextToken::Word(word) => {
            encoder.u8(WORD);
            match word.value {
                DisplayWordValue::Color(color) => {
                    encoder.u8(COLOR_WORD);
                    encoder.u8(mana_color_tag(color));
                }
                DisplayWordValue::Subtype(id) => {
                    encoder.u8(SUBTYPE_WORD);
                    encode_id(encoder, id);
                }
            }
            encoder.u8(form_tag(word.form));
            encoder.bool(word.article);
            encoder.string(&word.text)
        }
        RulesTextToken::Number(_)
        | RulesTextToken::LiteralCardName(_)
        | RulesTextToken::Keyword(..)
        | RulesTextToken::CardType(..)
        | RulesTextToken::Subtype(..)
        | RulesTextToken::Color(..)
        | RulesTextToken::Zone(_)
        | RulesTextToken::PlayerReference(..)
        | RulesTextToken::Counter(_) => Err(ArtifactError::UnknownTag {
            kind: "display token",
            tag: token.token_kind() as u32,
        }),
    }
}

fn decode_token(decoder: &mut Decoder<'_>) -> Result<RulesTextToken, ArtifactError> {
    Ok(match decoder.u8()? {
        TEXT => RulesTextToken::Text(decoder.string()?),
        MANA_SYMBOL => RulesTextToken::ManaSymbol(decode_mana_symbol(decoder)?),
        TAP => RulesTextToken::TapSymbol,
        UNTAP => RulesTextToken::UntapSymbol,
        CARD_NAME => RulesTextToken::CardName(decode_id(decoder)?),
        SHORT_CARD_NAME => RulesTextToken::ShortCardName(decode_id(decoder)?),
        WORD => RulesTextToken::Word(DisplayWord {
            value: match decoder.u8()? {
                COLOR_WORD => DisplayWordValue::Color(decode_mana_color(decoder.u8()?)?),
                SUBTYPE_WORD => DisplayWordValue::Subtype(decode_id(decoder)?),
                tag => return Err(unknown("display word", tag)),
            },
            form: decode_form(decoder.u8()?)?,
            article: decoder.bool()?,
            text: decoder.string()?,
        }),
        tag => return Err(unknown("display token", tag)),
    })
}

const fn form_tag(form: DisplayWordForm) -> u8 {
    match form {
        DisplayWordForm::Singular => 1,
        DisplayWordForm::Plural => 2,
        DisplayWordForm::Invariant => 3,
        DisplayWordForm::Non => 4,
        DisplayWordForm::Walk => 5,
    }
}

fn decode_form(tag: u8) -> Result<DisplayWordForm, ArtifactError> {
    Ok(match tag {
        1 => DisplayWordForm::Singular,
        2 => DisplayWordForm::Plural,
        3 => DisplayWordForm::Invariant,
        4 => DisplayWordForm::Non,
        5 => DisplayWordForm::Walk,
        tag => return Err(unknown("display word form", tag)),
    })
}
