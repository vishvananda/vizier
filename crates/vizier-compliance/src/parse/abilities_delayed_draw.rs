use super::proto;
use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation,
    rule_key_value, token_integer, token_word,
};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    if head.len() == 4
        && token_word(head.get(1)) == Some("source_enters")
        && token_word(head.get(2)) == Some("draw_cards")
        && token_integer(head.get(3)) == Some(1)
    {
        return Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation("source_enters_draw_card", Vec::new())],
        ));
    }
    (head.len() == 3
        && token_word(head.get(1)) == Some("source_enters")
        && token_word(head.get(2)) == Some("schedule_draw_next_upkeep"))
    .then(|| {
        ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_enters_schedule_draw_next_upkeep",
                Vec::new(),
            )],
        )
    })
}

pub(super) fn parse_spell(
    ability: &Statement,
) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    match token_word(ability.head.get(1)) {
        Some("schedule_draw_next_upkeep") if ability.head.len() == 2 => {
            Ok(Some(operation("schedule_draw_next_upkeep", Vec::new())))
        }
        Some("draw_cards") if ability.head.len() == 3 => {
            let count = match ability.head.get(2) {
                Some(value) if token_word(Some(value)) == Some("chosen_x") => {
                    rule_key_value("chosen_x")
                }
                value => integer_value(
                    token_integer(value)
                        .filter(|count| *count > 0)
                        .ok_or_else(|| invalid_at(&ability.span, "draw count must be positive"))?,
                ),
            };
            Ok(Some(operation("draw_cards", vec![count])))
        }
        _ => Ok(None),
    }
}
