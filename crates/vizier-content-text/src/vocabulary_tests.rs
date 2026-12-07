use crate::vocabulary::valid_words;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Symbol {
    Aether,
    Steam,
}
crate::define_vocabulary! {
    const SYMBOLS: Symbol { Symbol::Aether => "Æther", Symbol::Steam => "Steam" }
    const fn name;
    fn parse;
}
const STEAM: &str = name(Symbol::Steam);
#[test]
fn declared_vocabulary_round_trips_without_case_or_whitespace_normalization() {
    assert_eq!(STEAM, "Steam");
    for entry in SYMBOLS {
        assert_eq!(name(entry.value), entry.word);
        assert_eq!(parse(entry.word), Some(entry.value));
    }
    for unknown in ["", "steam", "STEAM", "Steam ", " Steam", "Aether", "ÆTHER"] {
        assert_eq!(parse(unknown), None);
    }
}
#[test]
fn vocabulary_validation_refuses_empty_or_ambiguous_spellings() {
    assert!(valid_words(&["one", "two", "Three"]));
    assert!(!valid_words(&[]));
    assert!(!valid_words(&[""]));
    assert!(!valid_words(&["one", "two", "one"]));
    assert!(!valid_words(&["Æther", "Steam", "Æther"]));
}
