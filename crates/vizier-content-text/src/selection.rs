//! Selection predicates over game leaves, and the layered selector grammar.
//!
//! Base owns the algebra and the parse; a game owns its characteristic, region
//! and extension leaves, the words that spell them (`SelectorDialect`), and the
//! lowering to its own representation, which refuses what it cannot represent
//! exactly (design/rules-text-grammar.md, "Selection").

use std::fmt::Debug;

use crate::gap::{Component, TextGap};
use crate::grammar::Row;

#[path = "selection_trailing.rs"]
mod trailing;

/// The leaves one game's selections are built from. The implementing type is a
/// marker; the derives let `Selection` derive its own.
pub trait SelectionVocabulary: Debug + Clone + PartialEq + Eq {
    /// A printed characteristic: a card type, subtype, supertype, color or kind.
    type Characteristic: Debug + Clone + PartialEq + Eq;
    /// Where a selected card is: the game's zone or region leaf.
    type Region: Debug + Clone + PartialEq + Eq;
    /// A predicate only this game has.
    type Extension: Debug + Clone + PartialEq + Eq;
}

/// A player's relation to the source's controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerRelation {
    SourceController,
    OpponentOfSourceController,
}

/// What a selected object must satisfy. `All(vec![])` selects every object the
/// clause shape ranges over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection<V: SelectionVocabulary> {
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Has(V::Characteristic),
    ControlledBy(PlayerRelation),
    OwnedBy(PlayerRelation),
    In(V::Region),
    Source,
    OtherThanSource,
    Extension(V::Extension),
}

impl<V: SelectionVocabulary> Selection<V> {
    /// The conjunction of `parts`, flattened: nested `All`s merge and one part is itself.
    #[must_use]
    pub fn all(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut flat = Vec::new();
        for part in parts {
            match part {
                Self::All(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        if flat.len() == 1 {
            flat.remove(0)
        } else {
            Self::All(flat)
        }
    }

    /// The parts a conjunction requires; any other selection is its own only part.
    #[must_use]
    pub fn conjuncts(&self) -> &[Self] {
        match self {
            Self::All(parts) => parts,
            other => std::slice::from_ref(other),
        }
    }
}

/// The grammatical number a clause shape asks of its head noun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    Singular,
    Plural,
}

/// The words one dialect spells selections with. Base calls these layer by
/// layer; it never names a word itself.
pub trait SelectorDialect {
    type Vocabulary: SelectionVocabulary;

    /// Phrases after the head noun ("you control"), stripped longest first and
    /// repeatedly; each row includes the space that joins it to the head.
    fn trailing(&self) -> &[Row<Selection<Self::Vocabulary>>];

    /// A value-bearing post-head predicate supplied by the game's dialect.
    /// The returned span must be a proper prefix of `text`; the shared grammar
    /// combines it with static rows using the longest matching suffix.
    fn trailing_predicate<'a>(
        &self,
        _text: &'a str,
    ) -> Option<(&'a str, Selection<Self::Vocabulary>)> {
        None
    }

    /// The word joining alternatives ("or"), when the dialect has one.
    fn alternative(&self) -> Option<&str>;

    /// A head noun of one to `MAX_PHRASE_WORDS` words in the requested number.
    fn head(&self, words: &str, number: Number) -> Option<Selection<Self::Vocabulary>>;

    /// A qualifier before the head, of one to `MAX_PHRASE_WORDS` words.
    fn qualifier(&self, words: &str) -> Option<Selection<Self::Vocabulary>>;
}

/// The longest head or qualifier a dialect may spell, in words.
pub const MAX_PHRASE_WORDS: usize = 3;

/// Parse a selector span (`text`) against a dialect. A gap's span is relative to `text`.
///
/// # Errors
/// Returns a `Selector` gap at the first word no layer accepted.
pub fn parse<D: SelectorDialect>(
    dialect: &D,
    text: &str,
    number: Number,
) -> Result<Selection<D::Vocabulary>, TextGap> {
    let mut rest = text;
    let mut trailing = Vec::new();
    while let Some((before, selection)) = trailing::next(dialect, rest) {
        if before.is_empty() {
            break;
        }
        trailing.push(selection);
        rest = before;
    }
    trailing.reverse();
    let phrase = alternatives(dialect, rest, number)?;
    Ok(Selection::all(std::iter::once(phrase).chain(trailing)))
}

struct NounPhrase<V: SelectionVocabulary> {
    qualifiers: Vec<Selection<V>>,
    head: Selection<V>,
}

impl<V: SelectionVocabulary> NounPhrase<V> {
    fn selection(self) -> Selection<V> {
        Selection::all(
            self.qualifiers
                .into_iter()
                .chain(std::iter::once(self.head)),
        )
    }
}

/// "A or B" as alternative noun phrases, or as alternative qualifiers of one head
/// ("white or black creatures").
fn alternatives<D: SelectorDialect>(
    dialect: &D,
    text: &str,
    number: Number,
) -> Result<Selection<D::Vocabulary>, TextGap> {
    let parts = dialect
        .alternative()
        .map(|word| split_spans(text, word))
        .unwrap_or_default();
    if parts.len() < 2 {
        return noun_phrase(dialect, text, 0, number).map(NounPhrase::selection);
    }
    let heads: Result<Vec<_>, _> = parts
        .iter()
        .map(|&(start, part)| noun_phrase(dialect, part, start, number).map(NounPhrase::selection))
        .collect();
    let head_gap = match heads {
        Ok(heads) => return Ok(Selection::Any(heads)),
        Err(gap) => gap,
    };
    let Some((&(last_start, last), earlier)) = parts.split_last() else {
        return Err(head_gap);
    };
    let Ok(last) = noun_phrase(dialect, last, last_start, number) else {
        return Err(head_gap);
    };
    if last.qualifiers.is_empty() {
        return Err(head_gap);
    }
    let mut options = Vec::new();
    for &(start, part) in earlier {
        options.push(Selection::all(qualifiers(dialect, part, start)?));
    }
    options.push(Selection::all(last.qualifiers));
    Ok(Selection::all([Selection::Any(options), last.head]))
}

/// The head noun at the end of `text` and the qualifiers before it.
fn noun_phrase<D: SelectorDialect>(
    dialect: &D,
    text: &str,
    offset: usize,
    number: Number,
) -> Result<NounPhrase<D::Vocabulary>, TextGap> {
    let words = word_spans(text);
    let Some(&(last_start, last)) = words.last() else {
        return Err(TextGap::new(Component::Selector, offset, offset));
    };
    let head = (1..=MAX_PHRASE_WORDS.min(words.len()))
        .rev()
        .find_map(|count| {
            let start = words[words.len() - count].0;
            dialect
                .head(&text[start..], number)
                .map(|head| (start, head))
        });
    let Some((head_start, head)) = head else {
        return Err(TextGap::new(
            Component::Selector,
            offset + last_start,
            offset + last_start + last.len(),
        ));
    };
    let before = text[..head_start].trim_end();
    Ok(NounPhrase {
        qualifiers: qualifiers(dialect, before, offset)?,
        head,
    })
}

/// Qualifier words read left to right, the longest phrase a dialect spells first.
fn qualifiers<D: SelectorDialect>(
    dialect: &D,
    text: &str,
    offset: usize,
) -> Result<Vec<Selection<D::Vocabulary>>, TextGap> {
    let words = word_spans(text);
    let mut found = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let start = words[index].0;
        let matched = (1..=MAX_PHRASE_WORDS.min(words.len() - index))
            .rev()
            .find_map(|count| {
                let (last_start, last) = words[index + count - 1];
                dialect
                    .qualifier(&text[start..last_start + last.len()])
                    .map(|selection| (count, selection))
            });
        let Some((count, selection)) = matched else {
            let (_, word) = words[index];
            return Err(TextGap::new(
                Component::Selector,
                offset + start,
                offset + start + word.len(),
            ));
        };
        found.push(selection);
        index += count;
    }
    Ok(found)
}

/// Words separated by single spaces, with their byte offsets.
fn word_spans(text: &str) -> Vec<(usize, &str)> {
    let mut spans = Vec::new();
    let mut start = 0;
    for word in text.split(' ') {
        if !word.is_empty() {
            spans.push((start, word));
        }
        start += word.len() + 1;
    }
    spans
}

/// `text` split around the standalone word `separator`, with byte offsets.
fn split_spans<'a>(text: &'a str, separator: &str) -> Vec<(usize, &'a str)> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut conjunction = false;
    for (offset, word) in word_spans(text) {
        if word == separator {
            conjunction = true;
            if offset > start {
                parts.push((start, text[start..offset].trim_end()));
            }
            start = offset + word.len() + 1;
        } else if word.ends_with(',') {
            parts.push((start, text[start..offset + word.len() - 1].trim_end()));
            start = offset + word.len() + 1;
        }
    }
    if !conjunction {
        return Vec::new();
    }
    parts.push((start, &text[start.min(text.len())..]));
    parts
}
