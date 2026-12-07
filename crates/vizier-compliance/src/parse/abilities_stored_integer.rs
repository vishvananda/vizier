use super::{
    ComplianceError, Statement, ability_definition, boolean_value, integer_value, invalid_at,
    operation, proto, rule_key_value, token_integer, token_word,
};

const MAX_EXPRESSION_DEPTH: usize = 16;

pub(super) fn parse_static(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    match token_word(ability.head.get(1)) {
        Some("enters_choose_stored_integer") => {
            let (slot, minimum, maximum) = parse_bounds(ability, 2, 5)?;
            Ok(Some(definition(
                ordinal,
                "enters_choose_stored_integer",
                vec![
                    integer_value(i64::from(slot)),
                    integer_value(minimum),
                    integer_value(maximum),
                ],
            )))
        }
        Some("define_power_toughness") => parse_definition(ability, ordinal).map(Some),
        _ => Ok(None),
    }
}

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if token_word(ability.head.get(1)) != Some("upkeep_choose_stored_integer") {
        return Ok(None);
    }
    let (slot, minimum, maximum) = parse_bounds(ability, 2, 6)?;
    let optional = match token_word(ability.head.get(5)) {
        Some("true") => true,
        Some("false") => false,
        _ => {
            return Err(invalid_at(
                &ability.span,
                "stored upkeep choice optionality must be true or false",
            ));
        }
    };
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_choose_stored_integer",
            vec![
                integer_value(i64::from(slot)),
                integer_value(minimum),
                integer_value(maximum),
                boolean_value(optional),
            ],
        )],
    )))
}

fn parse_definition(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    reject_fields(ability)?;
    let mut cursor = 2;
    take_word(ability, &mut cursor, "power")?;
    let mut operands = vec![rule_key_value("power")];
    let has_power = parse_axis(ability, &mut cursor, &mut operands, 0)?;
    take_word(ability, &mut cursor, "toughness")?;
    operands.push(rule_key_value("toughness"));
    let has_toughness = parse_axis(ability, &mut cursor, &mut operands, 0)?;
    if cursor != ability.head.len() {
        return Err(invalid_at(
            &ability.span,
            "characteristic definition has trailing operands",
        ));
    }
    if !has_power && !has_toughness {
        return Err(invalid_at(
            &ability.span,
            "characteristic definition requires power or toughness",
        ));
    }
    Ok(definition(
        ordinal,
        "static_define_power_toughness",
        operands,
    ))
}

fn parse_axis(
    ability: &Statement,
    cursor: &mut usize,
    operands: &mut Vec<proto::Value>,
    depth: usize,
) -> Result<bool, ComplianceError> {
    if token_word(ability.head.get(*cursor)) == Some("none") {
        *cursor += 1;
        operands.push(rule_key_value("none"));
        return Ok(false);
    }
    parse_expression(ability, cursor, operands, depth)?;
    Ok(true)
}

fn parse_expression(
    ability: &Statement,
    cursor: &mut usize,
    operands: &mut Vec<proto::Value>,
    depth: usize,
) -> Result<(), ComplianceError> {
    if depth >= MAX_EXPRESSION_DEPTH {
        return Err(invalid_at(
            &ability.span,
            "characteristic expression exceeds the depth limit",
        ));
    }
    let operator = token_word(ability.head.get(*cursor)).ok_or_else(|| {
        invalid_at(
            &ability.span,
            "characteristic expression operator is missing",
        )
    })?;
    *cursor += 1;
    operands.push(rule_key_value(operator));
    match operator {
        "constant" => {
            operands.push(integer_value(take_integer(ability, cursor)?));
        }
        "stored_integer" => {
            let slot = take_integer(ability, cursor)?;
            u16::try_from(slot)
                .map_err(|_| invalid_at(&ability.span, "stored integer slot is out of range"))?;
            operands.push(integer_value(slot));
            operands.push(integer_value(take_integer(ability, cursor)?));
        }
        "count" => {
            let selector = token_word(ability.head.get(*cursor))
                .filter(|selector| {
                    matches!(
                        *selector,
                        "battlefield_creatures_named_source"
                            | "source_controller_non_wall_creatures"
                            | "source_controller_swamps"
                            | "source_controller_or_attacking_defender_forests"
                            | "opponents_artifacts"
                    )
                })
                .ok_or_else(|| {
                    invalid_at(
                        &ability.span,
                        "characteristic count selector is unsupported",
                    )
                })?;
            *cursor += 1;
            operands.push(rule_key_value(selector));
        }
        "add" | "subtract" => {
            parse_expression(ability, cursor, operands, depth + 1)?;
            parse_expression(ability, cursor, operands, depth + 1)?;
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "characteristic expression operator is unsupported",
            ));
        }
    }
    Ok(())
}

fn parse_bounds(
    ability: &Statement,
    first: usize,
    expected_length: usize,
) -> Result<(u16, i64, i64), ComplianceError> {
    reject_fields(ability)?;
    if ability.head.len() != expected_length {
        return Err(invalid_at(
            &ability.span,
            "stored integer choice requires slot, minimum, and maximum",
        ));
    }
    let slot = token_integer(ability.head.get(first))
        .and_then(|slot| u16::try_from(slot).ok())
        .ok_or_else(|| invalid_at(&ability.span, "stored integer slot is out of range"))?;
    let minimum = token_integer(ability.head.get(first + 1))
        .ok_or_else(|| invalid_at(&ability.span, "stored integer minimum is required"))?;
    let maximum = token_integer(ability.head.get(first + 2))
        .ok_or_else(|| invalid_at(&ability.span, "stored integer maximum is required"))?;
    if minimum > maximum {
        return Err(invalid_at(
            &ability.span,
            "stored integer minimum exceeds maximum",
        ));
    }
    Ok((slot, minimum, maximum))
}

fn take_word(
    ability: &Statement,
    cursor: &mut usize,
    expected: &str,
) -> Result<(), ComplianceError> {
    if token_word(ability.head.get(*cursor)) != Some(expected) {
        return Err(invalid_at(
            &ability.span,
            format!("expected characteristic axis {expected}"),
        ));
    }
    *cursor += 1;
    Ok(())
}

fn take_integer(ability: &Statement, cursor: &mut usize) -> Result<i64, ComplianceError> {
    let value = token_integer(ability.head.get(*cursor))
        .ok_or_else(|| invalid_at(&ability.span, "characteristic integer is required"))?;
    *cursor += 1;
    Ok(value)
}

fn reject_fields(ability: &Statement) -> Result<(), ComplianceError> {
    if ability.children.is_some() {
        return Err(invalid_at(
            &ability.span,
            "stored integer abilities do not accept fields",
        ));
    }
    Ok(())
}

fn definition(
    ordinal: usize,
    operation_key: &str,
    operands: Vec<proto::Value>,
) -> proto::AbilityDefinition {
    ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_key, operands)],
    )
}
