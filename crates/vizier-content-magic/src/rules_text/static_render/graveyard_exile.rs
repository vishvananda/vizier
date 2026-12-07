use crate::{CardNameId, RulesTextToken};

pub(super) fn render(name: CardNameId) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text("If ".to_owned()),
        RulesTextToken::CardName(name),
        RulesTextToken::Text(
            " would be put into a graveyard from anywhere, exile it instead.".to_owned(),
        ),
    ]
}
