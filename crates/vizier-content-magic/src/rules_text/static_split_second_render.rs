use super::super::token::RulesTextToken;

pub(super) fn render(reminders: bool) -> Vec<RulesTextToken> {
    let mut text = "Split second".to_owned();
    if reminders {
        text.push_str(" (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)");
    }
    vec![RulesTextToken::Text(text)]
}
