use super::token::RulesTextToken;

pub(super) fn render() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "You may have this creature assign its combat damage as though it weren't blocked.".into(),
    )]
}
