//! Shared exact lookup for closed, game-owned presentation vocabularies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VocabularyEntry<T> {
    pub value: T,
    pub word: &'static str,
}
/// Parse only a declared spelling. Case, whitespace and aliases remain game policy.
#[must_use]
pub fn parse<T: Copy>(entries: &[VocabularyEntry<T>], word: &str) -> Option<T> {
    entries
        .iter()
        .find(|entry| entry.word == word)
        .map(|entry| entry.value)
}
#[doc(hidden)]
#[must_use]
pub const fn valid_words(words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < words.len() {
        if words[i].is_empty() {
            return false;
        }
        let mut j = 0;
        while j < i {
            if same_word(words[i], words[j]) {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}
pub(crate) const fn same_word(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut i = 0;
    while i < left.len() {
        if left[i] != right[i] {
            return false;
        }
        i += 1;
    }
    true
}
/// Declare a typed vocabulary once for exact parsing and const rendering.
/// The exhaustive match forces review when the game adds an enum variant.
/// Empty or duplicate words fail constant evaluation; repeated variants are
/// rejected as unreachable match arms. Source aliases belong in a game adapter.
///
/// Missing enum variants cannot silently disappear from the vocabulary:
/// ```compile_fail
/// #[derive(Clone, Copy)] enum Kind { Part, Character }
/// vizier_content_text::define_vocabulary! {
///     const KINDS: Kind { Kind::Part => "Part" }
///     const fn kind_name;
///     fn parse_kind;
/// }
/// ```
/// Distinct typed values cannot claim the same spelling:
/// ```compile_fail
/// #[derive(Clone, Copy)] enum Kind { Part, Character }
/// vizier_content_text::define_vocabulary! {
///     const KINDS: Kind { Kind::Part => "unit", Kind::Character => "unit" }
///     const fn kind_name;
///     fn parse_kind;
/// }
/// ```
#[macro_export]
macro_rules! define_vocabulary {
    (
        $table_vis:vis const $table:ident: $ty:ty { $($variant:path => $word:literal),+ $(,)? }
        $render_vis:vis const fn $render:ident;
        $parse_vis:vis fn $parse:ident;
    ) => {
        $table_vis const $table: &[$crate::vocabulary::VocabularyEntry<$ty>] = &[
            $($crate::vocabulary::VocabularyEntry { value: $variant, word: $word }),+
        ];
        const _: () = assert!(
            $crate::vocabulary::valid_words(&[$($word),+]),
            "vocabulary words must be nonempty and unique"
        );
        #[must_use]
        #[forbid(unreachable_patterns)]
        $render_vis const fn $render(value: $ty) -> &'static str {
            match value { $($variant => $word),+ }
        }
        #[must_use]
        $parse_vis fn $parse(word: &str) -> Option<$ty> {
            $crate::vocabulary::parse($table, word)
        }
    };
}
