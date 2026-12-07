use crate::gap::{Component, TextGap};
use crate::grammar::{self, Row};
use crate::selection::{
    Number, PlayerRelation, Selection, SelectionVocabulary, SelectorDialect, parse,
};

#[path = "selection_trailing_tests.rs"]
mod trailing;

/// A toy game: kinds, two hues, a hand region and one extension. Its words are
/// test rows; base declares none.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Toy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trait {
    Unit,
    Tower,
    Golden,
    Silver,
    Knight,
    Errant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Hand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Resting,
    AtMost(u32),
}

impl SelectionVocabulary for Toy {
    type Characteristic = Trait;
    type Region = Place;
    type Extension = Extra;
}

type Sel = Selection<Toy>;

struct Dialect {
    trailing: Vec<Row<Sel>>,
}

impl Dialect {
    fn new() -> Self {
        Self {
            trailing: vec![
                Row::new(
                    " you control",
                    Sel::ControlledBy(PlayerRelation::SourceController),
                ),
                Row::new(
                    " your rivals control",
                    Sel::ControlledBy(PlayerRelation::OpponentOfSourceController),
                ),
                Row::new(" in your hand", Sel::In(Place::Hand)),
            ],
        }
    }
}

impl SelectorDialect for Dialect {
    type Vocabulary = Toy;

    fn trailing(&self) -> &[Row<Sel>] {
        &self.trailing
    }

    fn alternative(&self) -> Option<&str> {
        Some("or")
    }

    fn head(&self, words: &str, number: Number) -> Option<Sel> {
        let rows = match number {
            Number::Singular => [
                Row::new("unit", Trait::Unit),
                Row::new("tower", Trait::Tower),
            ],
            Number::Plural => [
                Row::new("units", Trait::Unit),
                Row::new("towers", Trait::Tower),
            ],
        };
        if words == "things" && number == Number::Plural {
            return Some(Sel::All(Vec::new()));
        }
        grammar::exact(&rows, words).copied().map(Sel::Has)
    }

    fn qualifier(&self, words: &str) -> Option<Sel> {
        match words {
            "golden" => Some(Sel::Has(Trait::Golden)),
            "silver" => Some(Sel::Has(Trait::Silver)),
            "nongolden" => Some(Sel::Not(Box::new(Sel::Has(Trait::Golden)))),
            "knight errant" => Some(Sel::Has(Trait::Knight)),
            "errant" => Some(Sel::Has(Trait::Errant)),
            "other" => Some(Sel::OtherThanSource),
            "resting" => Some(Sel::Extension(Extra::Resting)),
            _ => None,
        }
    }
}

fn plural(text: &str) -> Result<Sel, TextGap> {
    parse(&Dialect::new(), text, Number::Plural)
}

#[test]
fn layers_read_qualifiers_head_and_trailing_phrases() {
    assert_eq!(
        plural("other golden units you control"),
        Ok(Sel::All(vec![
            Sel::OtherThanSource,
            Sel::Has(Trait::Golden),
            Sel::Has(Trait::Unit),
            Sel::ControlledBy(PlayerRelation::SourceController),
        ]))
    );
    assert_eq!(plural("units"), Ok(Sel::Has(Trait::Unit)));
    assert_eq!(
        parse(
            &Dialect::new(),
            "tower your rivals control",
            Number::Singular
        ),
        Ok(Sel::All(vec![
            Sel::Has(Trait::Tower),
            Sel::ControlledBy(PlayerRelation::OpponentOfSourceController),
        ]))
    );
}

#[test]
fn trailing_phrases_strip_repeatedly_and_keep_reading_order() {
    trailing::value_predicates_compose_and_require_progress();
    assert_eq!(
        plural("units in your hand you control"),
        Ok(Sel::All(vec![
            Sel::Has(Trait::Unit),
            Sel::In(Place::Hand),
            Sel::ControlledBy(PlayerRelation::SourceController),
        ]))
    );
}

#[test]
fn the_longest_multi_word_qualifier_wins() {
    assert_eq!(
        plural("knight errant units"),
        Ok(Sel::All(vec![
            Sel::Has(Trait::Knight),
            Sel::Has(Trait::Unit)
        ]))
    );
}

#[test]
fn alternatives_are_whole_noun_phrases_or_qualifiers_of_one_head() {
    assert_eq!(
        plural("units, golden units, or towers"),
        plural("units or golden units or towers")
    );
    assert!(plural("units, towers").is_err());
    assert!(plural("units,, or towers").is_err());
    assert_eq!(
        plural("units or towers"),
        Ok(Sel::Any(vec![
            Sel::Has(Trait::Unit),
            Sel::Has(Trait::Tower)
        ]))
    );
    assert_eq!(
        plural("golden or silver units you control"),
        Ok(Sel::All(vec![
            Sel::Any(vec![Sel::Has(Trait::Golden), Sel::Has(Trait::Silver)]),
            Sel::Has(Trait::Unit),
            Sel::ControlledBy(PlayerRelation::SourceController),
        ]))
    );
}

#[test]
fn a_head_that_selects_everything_is_the_empty_conjunction() {
    assert_eq!(plural("resting things"), Ok(Sel::Extension(Extra::Resting)));
    assert_eq!(plural("things"), Ok(Sel::All(Vec::new())));
}

#[test]
fn the_gap_names_the_first_word_no_layer_read() {
    let text = "other copper units you control";
    let gap = plural(text).unwrap_err();
    assert_eq!(gap, TextGap::new(Component::Selector, 6, 12));
    assert_eq!(gap.text(text), Some("copper"));
    let missing_head = plural("golden wizards").unwrap_err();
    assert_eq!(missing_head.text("golden wizards"), Some("wizards"));
    // The number is the clause shape's: a singular head does not satisfy a plural subject.
    assert!(plural("unit").is_err());
    assert!(plural("").is_err());
}

#[test]
fn a_failed_alternative_reports_its_own_offset() {
    let text = "units or copper towers";
    let gap = plural(text).unwrap_err();
    assert_eq!(gap.text(text), Some("copper"));
}

#[test]
fn conjunctions_flatten_and_expose_their_parts() {
    let nested = Sel::all([
        Sel::all([Sel::Has(Trait::Unit), Sel::Source]),
        Sel::OtherThanSource,
    ]);
    assert_eq!(nested.conjuncts().len(), 3);
    assert_eq!(Sel::all([Sel::Source]), Sel::Source);
    assert_eq!(Sel::Source.conjuncts(), &[Sel::Source]);
}

#[test]
fn grammar_rows_match_longest_and_leftmost() {
    let rows = [Row::new(" a", 1), Row::new(" a b", 2), Row::new(" c", 3)];
    assert_eq!(grammar::longest_suffix(&rows, "x a b"), Some(("x", &2)));
    assert_eq!(grammar::longest_prefix(&rows, " a b y"), Some((&2, " y")));
    assert_eq!(
        grammar::split_first(&rows, "x c y a"),
        Some(("x", &3, " y a"))
    );
    assert_eq!(grammar::exact(&rows, " c"), Some(&3));
    assert_eq!(grammar::exact(&rows, "c"), None);
}
