use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation, proto,
    token_integer, token_word,
};

pub(super) fn parse_static(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("source_controller_may_play_any_number_of_lands") {
        return Ok(None);
    }
    if head.len() != 2 || ability.children.is_some() {
        return Err(invalid_at(
            &ability.span,
            "unlimited land-play permission takes no operands or fields",
        ));
    }
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_unlimited_land_plays", Vec::new())],
    )))
}

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("source_controller_plays_land") {
        return Ok(None);
    }
    if head.len() != 6
        || token_word(head.get(2)) != Some("after_first_this_turn")
        || token_word(head.get(3)) != Some("effect")
        || token_word(head.get(4)) != Some("damage_source_controller")
        || token_integer(head.get(5)).is_none_or(|amount| amount <= 0)
        || ability.children.is_some()
    {
        return Err(invalid_at(
            &ability.span,
            "later-land trigger requires positive source-controller damage",
        ));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "land_play_after_first_damage_controller",
            vec![integer_value(
                token_integer(head.get(5)).expect("validated damage amount"),
            )],
        )],
    )))
}
