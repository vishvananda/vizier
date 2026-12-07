use super::{
    ComplianceError, Statement, ability_definition, boolean_value, integer_value, mana_kind,
    mana_kind_value, operation, proto, rule_key_value, token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() == 3
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("create_token")
    {
        return super::token::parse_source_death_immediate(ability, ordinal).map(Some);
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("draw_cards")
        && token_word(head.get(4)) == Some("source_controller")
    {
        let count = token_integer(head.get(5))
            .filter(|count| *count > 0)
            .ok_or_else(|| ComplianceError::invalid("source-death draw count must be positive"))?;
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation("source_dies_draw", vec![integer_value(count)])],
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("schedule_token")
        && token_word(head.get(3)) == Some("next_end_step")
    {
        return super::token::parse_source_death(ability, ordinal).map(Some);
    }
    if head.len() == 7
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("add_mana")
        && token_word(head.get(4)) == Some("source_controller")
    {
        let kind = mana_kind(token_word(head.get(5)), ability)?;
        let amount = token_integer(head.get(6))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| ComplianceError::invalid("source-death mana amount must be positive"))?;
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_dies_add_mana",
                vec![mana_kind_value(kind), integer_value(amount)],
            )],
        )));
    }
    if head.len() == 5
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("destroy_related")
        && token_word(head.get(3)) == Some("combat_opponent")
        && token_word(head.get(4)) == Some("false")
    {
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_dies_destroy_related",
                vec![rule_key_value("combat_opponent"), boolean_value(false)],
            )],
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("arm_counter_cleanup")
        && token_word(head.get(3)) == Some("mire")
    {
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_dies_arm_counter_cleanup",
                vec![rule_key_value("mire")],
            )],
        )));
    }
    if head.len() == 3
        && token_word(head.get(1)) == Some("source_to_graveyard")
        && token_word(head.get(2)) == Some("controller_loses_game")
    {
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_to_graveyard_controller_loses_game",
                Vec::new(),
            )],
        )));
    }
    Ok((head.len() == 3
        && token_word(head.get(1)) == Some("source_dies")
        && token_word(head.get(2)) == Some("lose_owner_half_life_rounded_up"))
    .then(|| {
        ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_dies_owner_loses_half_life_rounded_up",
                Vec::new(),
            )],
        )
    }))
}
