//! Executable keywords use the same inline spelling as intrinsic token keywords.
use super::{RulesTextToken, TermCase, TokenBuilder};

pub(super) fn append(
    output: &mut TokenBuilder,
    tokens: &[RulesTextToken],
    index: usize,
    intrinsic_count: usize,
    sentence: bool,
    bands_with_other: bool,
) -> bool {
    let [RulesTextToken::Keyword(keyword, _)] = tokens else {
        return false;
    };
    output.text(if bands_with_other && index == 0 {
        ". It has "
    } else if index == 0 && intrinsic_count == 0 {
        if sentence { "" } else { " with " }
    } else {
        " and "
    });
    output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
    true
}
