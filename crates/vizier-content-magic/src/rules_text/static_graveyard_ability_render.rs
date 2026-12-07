use super::RulesTextToken;

pub(super) fn render() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "As long as this creature is on the battlefield, it has all activated abilities of all creature cards in all graveyards."
            .to_owned(),
    )]
}
