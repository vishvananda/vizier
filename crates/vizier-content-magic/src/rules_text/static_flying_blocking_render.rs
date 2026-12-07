use super::token::RulesTextToken;

pub(super) fn render() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "All creatures with flying able to block this creature do so.".to_owned(),
    )]
}
