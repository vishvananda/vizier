//! Game-owned phrase rows and the matching base does over them.
//!
//! Base declares shapes and never a phrase: a dialect (such as Magic's Oracle
//! wording) supplies the rows that spell each part of a shape, and these
//! helpers find them. Matching is exact; case, aliases and spacing are the
//! dialect's choice (design/rules-text-grammar.md).

/// A phrase a dialect declares and the typed value it spells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<T> {
    pub phrase: &'static str,
    pub value: T,
}

impl<T> Row<T> {
    #[must_use]
    pub const fn new(phrase: &'static str, value: T) -> Self {
        Self { phrase, value }
    }
}

/// The value of the row that is all of `text`.
#[must_use]
pub fn exact<'r, T>(rows: &'r [Row<T>], text: &str) -> Option<&'r T> {
    rows.iter()
        .find(|row| row.phrase == text)
        .map(|row| &row.value)
}

/// The longest row that begins `text`, its value, and the text after it.
#[must_use]
pub fn longest_prefix<'r, 'a, T>(rows: &'r [Row<T>], text: &'a str) -> Option<(&'r T, &'a str)> {
    rows.iter()
        .filter(|row| !row.phrase.is_empty())
        .filter_map(|row| Some((row, text.strip_prefix(row.phrase)?)))
        .max_by_key(|(row, _)| row.phrase.len())
        .map(|(row, rest)| (&row.value, rest))
}

/// The longest row that ends `text`, the text before it, and its value.
#[must_use]
pub fn longest_suffix<'r, 'a, T>(rows: &'r [Row<T>], text: &'a str) -> Option<(&'a str, &'r T)> {
    rows.iter()
        .filter(|row| !row.phrase.is_empty())
        .filter_map(|row| Some((row, text.strip_suffix(row.phrase)?)))
        .max_by_key(|(row, _)| row.phrase.len())
        .map(|(row, before)| (before, &row.value))
}

/// The text before and after the first occurrence of any row, the longest row
/// winning where two start at the same place.
#[must_use]
pub fn split_first<'r, 'a, T>(
    rows: &'r [Row<T>],
    text: &'a str,
) -> Option<(&'a str, &'r T, &'a str)> {
    rows.iter()
        .filter(|row| !row.phrase.is_empty())
        .filter_map(|row| Some((text.find(row.phrase)?, row)))
        .min_by_key(|(start, row)| (*start, std::cmp::Reverse(row.phrase.len())))
        .map(|(start, row)| {
            (
                &text[..start],
                &row.value,
                &text[start + row.phrase.len()..],
            )
        })
}
