use super::{color_matches, nontoken_relation_matches, token_relation_matches};
use vizier_content_magic::{ColorSet, ManaColor};

#[cfg_attr(test, test)]
pub fn color_selector_cases_match() {
    negated_color_selector_excludes_black_from_multicolor_and_colorless_creatures();
    positive_color_selector_matches_any_permanent_with_that_color();
    nontoken_selection_rejects_tokens_missing_objects_and_the_source();
    token_selection_respects_identity_and_missing_objects();
}

fn nontoken_selection_rejects_tokens_missing_objects_and_the_source() {
    assert!(nontoken_relation_matches(false, true, Some(false)));
    assert!(nontoken_relation_matches(false, false, Some(false)));
    assert!(!nontoken_relation_matches(false, false, Some(true)));
    assert!(!nontoken_relation_matches(false, false, None));
    assert!(!nontoken_relation_matches(true, true, Some(false)));
    assert!(nontoken_relation_matches(true, false, Some(false)));
    assert!(!nontoken_relation_matches(true, false, Some(true)));
    assert!(!nontoken_relation_matches(true, false, None));
}

fn token_selection_respects_identity_and_missing_objects() {
    assert!(token_relation_matches(false, true, Some(true)));
    assert!(token_relation_matches(false, false, Some(true)));
    assert!(!token_relation_matches(false, false, Some(false)));
    assert!(!token_relation_matches(false, false, None));
    assert!(!token_relation_matches(true, true, Some(true)));
    assert!(token_relation_matches(true, false, Some(true)));
    assert!(!token_relation_matches(true, false, Some(false)));
    assert!(!token_relation_matches(true, false, None));
}

pub fn negated_color_selector_excludes_black_from_multicolor_and_colorless_creatures() {
    let mut black = ColorSet::default();
    black.insert(ManaColor::Black);
    let mut black_green = black;
    black_green.insert(ManaColor::Green);
    let mut green = ColorSet::default();
    green.insert(ManaColor::Green);
    let colorless = ColorSet::default();

    assert!(!color_matches(Some(ManaColor::Black), true, black));
    assert!(!color_matches(Some(ManaColor::Black), true, black_green));
    assert!(color_matches(Some(ManaColor::Black), true, green));
    assert!(color_matches(Some(ManaColor::Black), true, colorless));
}

pub fn positive_color_selector_matches_any_permanent_with_that_color() {
    let mut black_green = ColorSet::default();
    black_green.insert(ManaColor::Black);
    black_green.insert(ManaColor::Green);
    let mut green = ColorSet::default();
    green.insert(ManaColor::Green);

    assert!(color_matches(Some(ManaColor::Black), false, black_green));
    assert!(!color_matches(Some(ManaColor::Black), false, green));
}
