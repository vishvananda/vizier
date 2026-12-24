//! The color words of an ability. One word of an activated ability keeps its
//! own field, so a set of one color has the same bytes as before the list.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, invalid};
use crate::wire::domain_codec::{decode_color, encode_color};
use vizier_magic::state::Color;

/// Words without repeats in color order. Five words are "all colors", which
/// names no color word.
fn canonical(words: &[Color]) -> Wired<()> {
    if words.len() <= 4 && words.windows(2).all(|pair| pair[0] < pair[1]) {
        Ok(())
    } else {
        Err(invalid("graph.activated.color_words"))
    }
}

pub(super) fn encode(words: &[Color]) -> Wired<(Option<i32>, Vec<i32>)> {
    canonical(words)?;
    Ok(if let [word] = words {
        (Some(encode_color(*word)), Vec::new())
    } else {
        (None, words.iter().copied().map(encode_color).collect())
    })
}

pub(super) fn decode(word: Option<i32>, words: &[i32]) -> Wired<Vec<Color>> {
    if let Some(word) = word {
        if !words.is_empty() {
            return Err(invalid("graph.activated.color_words"));
        }
        return Ok(vec![decode_color(word)?]);
    }
    if words.len() == 1 {
        return Err(invalid("graph.activated.color_words"));
    }
    decode_list(words)
}

pub(super) fn encode_list(words: &[Color]) -> Wired<Vec<i32>> {
    canonical(words)?;
    Ok(words.iter().copied().map(encode_color).collect())
}

pub(super) fn decode_list(words: &[i32]) -> Wired<Vec<Color>> {
    if words.len() > 4 {
        return Err(invalid("graph.activated.color_words"));
    }
    let words = words
        .iter()
        .copied()
        .map(decode_color)
        .collect::<Result<Vec<_>, _>>()?;
    canonical(&words)?;
    Ok(words)
}
