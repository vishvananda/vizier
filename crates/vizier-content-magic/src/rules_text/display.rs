//! Display templates written at pack build from the Oracle AST.
//!
//! A definition that node lowering emitted carries its rules text as a
//! template. The renderer prints the template and does not decode the
//! definition's programs.

use super::RulesTextToken;
use crate::{BasicLandType, ManaColor, SubtypeId};

/// The rules text of one ability definition.
///
/// The catalog hash excludes the template, so a display change does not
/// change the definition's identity. The tokens come from the node's Oracle
/// source text, as Oracle Grammar attributes it. A self-reference is a card
/// name token, which the renderer rewrites to the object's current name. A
/// color word or subtype is a [`DisplayWord`], which a text-changing effect
/// can replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayTemplate {
    pub tokens: Vec<RulesTextToken>,
}

/// A color word or subtype that a template spells, as printed.
///
/// A text-changing effect replaces color words and basic land types (CR
/// 612). The renderer then spells the new value in the same form and makes
/// a linked article agree with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayWord {
    pub value: DisplayWordValue,
    pub form: DisplayWordForm,
    /// Whether the text before the word ends with an indefinite article
    /// that agrees with it.
    pub article: bool,
    /// The printed spelling of the word.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayWordValue {
    Color(ManaColor),
    Subtype(SubtypeId),
}

/// The inflected form of a word, as Oracle Grammar reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayWordForm {
    Singular,
    Plural,
    /// One spelling for both numbers.
    Invariant,
    /// A negated form, such as `nonblue` or `non-Elf`.
    Non,
    /// A landwalk keyword, such as `islandwalk`.
    Walk,
}

/// The spelling of a color in a form, or `None` when the color has no
/// such form.
#[must_use]
pub fn color_spelling(color: ManaColor, form: DisplayWordForm) -> Option<String> {
    let name = match color {
        ManaColor::White => "white",
        ManaColor::Blue => "blue",
        ManaColor::Black => "black",
        ManaColor::Red => "red",
        ManaColor::Green => "green",
        ManaColor::Colorless => return None,
    };
    match form {
        DisplayWordForm::Invariant => Some(name.to_owned()),
        DisplayWordForm::Non => Some(format!("non{name}")),
        DisplayWordForm::Singular | DisplayWordForm::Plural | DisplayWordForm::Walk => None,
    }
}

/// The spelling of a basic land type in a form, or `None` when the type
/// has no such form.
#[must_use]
pub fn basic_land_type_spelling(land: BasicLandType, form: DisplayWordForm) -> Option<String> {
    let name = land.oracle_name();
    match (form, land) {
        (DisplayWordForm::Singular, _) | (DisplayWordForm::Plural, BasicLandType::Plains) => {
            Some(name.to_owned())
        }
        (DisplayWordForm::Invariant, BasicLandType::Plains) => Some(name.to_owned()),
        (DisplayWordForm::Invariant, _) => None,
        (DisplayWordForm::Plural, _) => Some(format!("{name}s")),
        (DisplayWordForm::Non, _) => Some(format!("non-{name}")),
        (DisplayWordForm::Walk, _) => Some(format!("{}walk", name.to_ascii_lowercase())),
    }
}

/// Respell a word for a replacement value, keeping the case of its first
/// letter.
pub(super) fn respell(word: &mut DisplayWord, value: DisplayWordValue, spelling: String) {
    let capital = word.text.chars().next().is_some_and(char::is_uppercase);
    let mut letters = spelling.chars();
    word.text = match letters.next() {
        Some(first) if capital => first.to_uppercase().chain(letters).collect(),
        _ => spelling,
    };
    word.value = value;
}

/// Make the article linked to the word at `index` agree with its spelling.
///
/// The article is the last word of the text token before the word. Only a
/// respelled word calls this: a printed article already agrees.
pub(super) fn agree_article(tokens: &mut [RulesTextToken], index: usize) {
    let Some((before, rest)) = tokens.split_at_mut_checked(index) else {
        return;
    };
    let (
        Some(RulesTextToken::Text(text)),
        Some(RulesTextToken::Word(DisplayWord {
            article: true,
            text: word,
            ..
        })),
    ) = (before.last_mut(), rest.first())
    else {
        return;
    };
    let vowel = word
        .chars()
        .next()
        .is_some_and(|first| "aeiouAEIOU".contains(first));
    let Some(stem) = text.strip_suffix(' ') else {
        return;
    };
    let (start, capital) = if let Some(head) = stem.strip_suffix("an").or(stem.strip_suffix('a')) {
        (head.len(), false)
    } else if let Some(head) = stem.strip_suffix("An").or(stem.strip_suffix('A')) {
        (head.len(), true)
    } else {
        return;
    };
    if stem[..start]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
    {
        return;
    }
    let article = match (vowel, capital) {
        (true, true) => "An ",
        (true, false) => "an ",
        (false, true) => "A ",
        (false, false) => "a ",
    };
    text.truncate(start);
    text.push_str(article);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn island(article: bool, text: &str) -> RulesTextToken {
        RulesTextToken::Word(DisplayWord {
            value: DisplayWordValue::Subtype(SubtypeId::from_index(0)),
            form: DisplayWordForm::Singular,
            article,
            text: text.to_owned(),
        })
    }

    #[test]
    fn a_linked_article_agrees_with_the_respelled_word() {
        let mut tokens = vec![
            RulesTextToken::Text("Search for an ".to_owned()),
            island(true, "Forest"),
        ];
        agree_article(&mut tokens, 1);
        assert_eq!(tokens[0], RulesTextToken::Text("Search for a ".to_owned()));
        let mut tokens = vec![
            RulesTextToken::Text("A ".to_owned()),
            island(true, "Island"),
        ];
        agree_article(&mut tokens, 1);
        assert_eq!(tokens[0], RulesTextToken::Text("An ".to_owned()));
    }

    #[test]
    fn an_unlinked_word_keeps_the_text_before_it() {
        let mut tokens = vec![
            RulesTextToken::Text("Destroy a ".to_owned()),
            island(false, "Island"),
        ];
        agree_article(&mut tokens, 1);
        assert_eq!(tokens[0], RulesTextToken::Text("Destroy a ".to_owned()));
        let mut tokens = vec![
            RulesTextToken::Text("Gamma ".to_owned()),
            island(true, "Island"),
        ];
        agree_article(&mut tokens, 1);
        assert_eq!(tokens[0], RulesTextToken::Text("Gamma ".to_owned()));
    }

    #[test]
    fn respelling_keeps_the_capital_of_the_printed_word() {
        let mut word = DisplayWord {
            value: DisplayWordValue::Color(ManaColor::Black),
            form: DisplayWordForm::Invariant,
            article: false,
            text: "Black".to_owned(),
        };
        let spelling = color_spelling(ManaColor::Red, word.form).unwrap();
        respell(&mut word, DisplayWordValue::Color(ManaColor::Red), spelling);
        assert_eq!(word.text, "Red");
        assert_eq!(word.value, DisplayWordValue::Color(ManaColor::Red));
    }

    #[test]
    fn spellings_cover_every_form_of_the_replaceable_words() {
        assert_eq!(
            color_spelling(ManaColor::Blue, DisplayWordForm::Non).as_deref(),
            Some("nonblue")
        );
        assert_eq!(
            color_spelling(ManaColor::Colorless, DisplayWordForm::Invariant),
            None
        );
        assert_eq!(
            basic_land_type_spelling(BasicLandType::Plains, DisplayWordForm::Plural).as_deref(),
            Some("Plains")
        );
        assert_eq!(
            basic_land_type_spelling(BasicLandType::Island, DisplayWordForm::Walk).as_deref(),
            Some("islandwalk")
        );
        assert_eq!(
            basic_land_type_spelling(BasicLandType::Swamp, DisplayWordForm::Invariant),
            None
        );
    }
}
