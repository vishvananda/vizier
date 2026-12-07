//! Numeric vocabulary and decimal syntax shared by source and presentation adapters.

/// Lexical acceptance only. The requested integer type still owns range checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalSyntax {
    /// ASCII digits, with no sign or redundant leading zero.
    Canonical,
    /// ASCII digits, optionally preceded by `+`, allowing redundant leading zeros.
    LeadingPlusAndZeros,
}

/// Parse a nonnegative decimal without normalizing whitespace or Unicode digits.
/// The caller selects the numeric domain through `T`; this does not impose a
/// game's separate choice-enumeration or execution bound.
#[must_use]
pub fn parse_decimal<T: std::str::FromStr>(value: &str, syntax: DecimalSyntax) -> Option<T> {
    let digits = match syntax {
        DecimalSyntax::Canonical => value,
        DecimalSyntax::LeadingPlusAndZeros => value.strip_prefix('+').unwrap_or(value),
    };
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || (syntax == DecimalSyntax::Canonical && digits.len() > 1 && digits.starts_with('0'))
    {
        return None;
    }
    value.parse().ok()
}

/// A sparse set of canonical count spellings, owned by a game's vocabulary.
/// Entries may be words or whole count phrases. Source-only aliases belong to
/// the game adapter, so adding one cannot change the canonical rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardinalVocabulary {
    entries: &'static [(u32, &'static str)],
}

impl CardinalVocabulary {
    /// Define unambiguous canonical spellings, normally in a constant.
    /// # Panics
    /// Refuses an empty table, empty spelling, repeated value or repeated spelling.
    ///
    /// Ambiguous numeric values fail constant evaluation:
    /// ```compile_fail
    /// use vizier_content_text::cardinal::CardinalVocabulary;
    /// const WORDS: CardinalVocabulary = CardinalVocabulary::new(&[(1, "one"), (1, "a")]);
    /// ```
    /// Ambiguous spellings fail constant evaluation too:
    /// ```compile_fail
    /// use vizier_content_text::cardinal::CardinalVocabulary;
    /// const WORDS: CardinalVocabulary = CardinalVocabulary::new(&[(1, "one"), (2, "one")]);
    /// ```
    #[must_use]
    pub const fn new(entries: &'static [(u32, &'static str)]) -> Self {
        assert!(!entries.is_empty(), "cardinal vocabulary must not be empty");
        let mut i = 0;
        while i < entries.len() {
            assert!(
                !entries[i].1.is_empty(),
                "cardinal spelling must not be empty"
            );
            let mut j = 0;
            while j < i {
                assert!(entries[i].0 != entries[j].0, "duplicate cardinal value");
                assert!(
                    !crate::vocabulary::same_word(entries[i].1, entries[j].1),
                    "duplicate cardinal spelling"
                );
                j += 1;
            }
            i += 1;
        }
        Self { entries }
    }

    /// Exact declared spelling only; grammatical aliases stay game-owned.
    #[must_use]
    pub fn parse_word(self, value: &str) -> Option<u32> {
        self.entries
            .iter()
            .find(|entry| entry.1 == value)
            .map(|entry| entry.0)
    }

    /// Parse a declared word or a decimal under the selected source policy.
    #[must_use]
    pub fn parse(self, value: &str, syntax: DecimalSyntax) -> Option<u32> {
        self.parse_word(value)
            .or_else(|| parse_decimal(value, syntax))
    }

    /// Return the canonical spelling, leaving numeric fallback and grammar to
    /// the renderer. The vocabulary need not cover a contiguous numeric range.
    #[must_use]
    pub fn word(self, value: u32) -> Option<&'static str> {
        self.entries
            .iter()
            .find(|entry| entry.0 == value)
            .map(|entry| entry.1)
    }
}

/// English count words shared by Oracle adapters; games retain aliases and bounds.
pub const ENGLISH_CARDINALS: CardinalVocabulary = CardinalVocabulary::new(&[
    (0, "zero"),
    (1, "one"),
    (2, "two"),
    (3, "three"),
    (4, "four"),
    (5, "five"),
    (6, "six"),
    (7, "seven"),
    (8, "eight"),
    (9, "nine"),
    (10, "ten"),
    (11, "eleven"),
    (12, "twelve"),
    (13, "thirteen"),
    (14, "fourteen"),
    (15, "fifteen"),
    (16, "sixteen"),
    (17, "seventeen"),
    (18, "eighteen"),
    (19, "nineteen"),
    (20, "twenty"),
]);
