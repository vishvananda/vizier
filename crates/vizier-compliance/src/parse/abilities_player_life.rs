use super::{Statement, ability_definition, operation, proto, token_word};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    if head.len() != 5
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("unique_greatest_life_player")
        || token_word(head.get(3)) != Some("gains_control")
        || token_word(head.get(4)) != Some("source")
    {
        return None;
    }
    Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_unique_greatest_life_player_controls_source",
            Vec::new(),
        )],
    ))
}
