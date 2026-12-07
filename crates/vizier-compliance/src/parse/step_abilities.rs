use super::abilities::{ability_definition, integer_value, operation};
use super::{ComplianceError, Statement, invalid_at, proto, token_integer, token_word};

pub(super) fn parse_active_player_turn_start_land_damage(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    (head.len() == 5
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(2)) == Some("active_player")
        && token_word(head.get(3)) == Some("effect")
        && token_word(head.get(4)) == Some("deal_damage_equal_to_turn_start_untapped_lands"))
    .then(|| {
        ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "upkeep_active_player_damage_equal_to_turn_start_untapped_lands",
                Vec::new(),
            )],
        )
    })
}

pub(super) fn parse_source_controller_draw_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 8
        || token_word(head.get(1)) != Some("draw_step")
        || token_word(head.get(2)) != Some("source_controller")
        || token_word(head.get(3)) != Some("source_tap")
        || token_word(head.get(4)) != Some("tapped")
        || token_word(head.get(5)) != Some("effect")
        || token_word(head.get(6)) != Some("deal_damage")
    {
        return Ok(None);
    }
    let amount = token_integer(head.get(7))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "trigger damage amount must be positive"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "draw_step_source_controller_tapped_damage",
            vec![integer_value(amount)],
        )],
    )))
}
