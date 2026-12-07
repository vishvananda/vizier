use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation, proto,
    rule_key_value, token_integer, token_word,
};

pub(super) fn parse_activated(ability: &Statement) -> Option<proto::TypedOperation> {
    if ability.head.len() == 5
        && token_word(ability.head.get(1)) == Some("put_source_counters")
        && token_word(ability.head.get(2)) == Some("plus_one_plus_one")
        && token_word(ability.head.get(4)) == Some("controller_upkeep")
    {
        let count = token_integer(ability.head.get(3)).filter(|count| *count > 0)?;
        return Some(operation(
            "put_source_counters",
            vec![
                rule_key_value("plus_one_plus_one"),
                integer_value(count),
                rule_key_value("controller_upkeep"),
            ],
        ));
    }
    let maximum = token_integer(ability.head.get(4)).filter(|maximum| *maximum > 0)?;
    (ability.head.len() == 6
        && token_word(ability.head.get(1)) == Some("put_source_counters_up_to_x")
        && token_word(ability.head.get(2)) == Some("plus_one_plus_zero")
        && token_word(ability.head.get(3)) == Some("maximum")
        && token_word(ability.head.get(5)) == Some("controller_upkeep"))
    .then(|| {
        operation(
            "put_source_counters_up_to_x",
            vec![
                rule_key_value("plus_one_plus_zero"),
                integer_value(maximum),
                rule_key_value("controller_upkeep"),
            ],
        )
    })
}

pub(super) fn parse_static(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() == 3 && token_word(head.get(1)) == Some("enters_with_variable_counters") {
        let counter = counter_kind(ability, head.get(2))?;
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "enters_with_variable_counters",
                vec![rule_key_value(counter)],
            )],
        )));
    }
    if head.len() == 3 && token_word(head.get(1)) == Some("counter_backed_self_prevention") {
        let counter = counter_kind(ability, head.get(2))?;
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation(
                "static_counter_backed_self_prevention",
                vec![rule_key_value(counter)],
            )],
        )));
    }
    if token_word(head.get(1)) != Some("enters_with_counters") {
        return Ok(None);
    }
    let counter = counter_kind(ability, head.get(2))?;
    let count = token_integer(head.get(3))
        .filter(|count| *count > 0 && head.len() == 4)
        .ok_or_else(|| invalid_at(&ability.span, "entry counter count must be positive"))?;
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "enters_with_counters",
            vec![rule_key_value(counter), integer_value(count)],
        )],
    )))
}

fn counter_kind<'a>(
    ability: &Statement,
    token: Option<&'a crate::Token>,
) -> Result<&'a str, ComplianceError> {
    token_word(token)
        .filter(|counter| {
            matches!(
                *counter,
                "plus_one_plus_one" | "plus_one_plus_zero" | "minus_one_minus_one" | "wind"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "power/toughness counter kind is unsupported"))
}

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    (head.len() == 7
        && token_word(head.get(1)) == Some("end_of_combat")
        && token_word(head.get(2)) == Some("source_attacked_or_blocked")
        && token_word(head.get(3)) == Some("effect")
        && token_word(head.get(4)) == Some("change_source_counter")
        && token_word(head.get(5)) == Some("plus_one_plus_zero")
        && token_integer(head.get(6)) == Some(-1))
    .then(|| {
        ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "end_of_combat_participated_change_source_counter",
                vec![rule_key_value("plus_one_plus_zero"), integer_value(-1)],
            )],
        )
    })
}
