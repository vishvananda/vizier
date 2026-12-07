use crate::{PermanentSetColor, RulesTextToken, TermCase};

pub(super) fn render_color_words(color: Option<PermanentSetColor>) -> Vec<RulesTextToken> {
    match color {
        Some(PermanentSetColor::Constant(color)) => vec![
            RulesTextToken::Color(color, TermCase::Lowercase),
            RulesTextToken::Text(" ".to_owned()),
        ],
        Some(PermanentSetColor::AnyOfTwo(first, second)) => vec![
            RulesTextToken::Color(first, TermCase::Lowercase),
            RulesTextToken::Text(" or ".to_owned()),
            RulesTextToken::Color(second, TermCase::Lowercase),
            RulesTextToken::Text(" ".to_owned()),
        ],
        _ => Vec::new(),
    }
}
