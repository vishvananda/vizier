use super::{ComplianceError, Statement, abilities, invalid_at, proto, token_integer, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() == 3
        && token_word(head.get(1)) == Some("controller_dealt_damage")
        && token_word(head.get(2)) == Some("sacrifice_nontoken_permanents_or_lose")
    {
        return Ok(Some(abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "controller_dealt_damage_sacrifice_nontoken_permanents_or_lose",
                Vec::new(),
            )],
        )));
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("source_damages_opponent")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("random_discard")
        && token_word(head.get(4)) == Some("that_player")
    {
        let count = token_integer(head.get(5))
            .filter(|count| *count > 0)
            .ok_or_else(|| invalid_at(&ability.span, "random discard count must be positive"))?;
        return Ok(Some(abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "damage_opponent_random_discard",
                vec![abilities::integer_value(count)],
            )],
        )));
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("source_damages_player")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("delayed_life_loss_unless_paid")
    {
        let loss = token_integer(head.get(4))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "delayed life loss must be positive"))?;
        let cost = token_integer(head.get(5))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| {
                invalid_at(&ability.span, "delayed cancellation cost must be positive")
            })?;
        return Ok(Some(abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "damage_player_delayed_life_loss_unless_paid",
                vec![
                    abilities::integer_value(loss),
                    abilities::integer_value(cost),
                ],
            )],
        )));
    }
    if head.len() == 5
        && token_word(head.get(1)) == Some("source_is_dealt_damage")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("put_plus_one_counter")
        && token_word(head.get(4)) == Some("source")
    {
        return Ok(Some(abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "source_is_dealt_damage_put_counter",
                Vec::new(),
            )],
        )));
    }
    Ok((head.len() == 5
        && token_word(head.get(1)) == Some("creature_damaged_by_source_dies")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("put_plus_one_counter")
        && token_word(head.get(4)) == Some("source"))
    .then(|| {
        abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "creature_damaged_by_source_dies_put_counter",
                Vec::new(),
            )],
        )
    }))
}
