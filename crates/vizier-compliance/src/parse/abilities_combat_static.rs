use super::{
    ComplianceError, Statement, ability_definition, card_type_value, color_value, integer_value,
    operation, subtype_value,
};
use crate::parse::{color, invalid_at, proto, token_integer, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() == 2 && token_word(head.get(1)) == Some("landwalk_does_not_apply") {
        return Ok(Some(static_operation(
            ordinal,
            "static_landwalk_does_not_apply",
            Vec::new(),
        )));
    }
    if head.len() == 2 && token_word(head.get(1)) == Some("attacks_each_combat_if_able") {
        return Ok(Some(ability_definition(
            format!("static_{ordinal}"),
            proto::AbilityKind::Static,
            Vec::new(),
            vec![operation("static_attacks_each_combat_if_able", Vec::new())],
        )));
    }
    if head.len() == 2 && token_word(head.get(1)) == Some("can_block_only_flying") {
        return Ok(Some(static_operation(
            ordinal,
            "static_can_block_only_flying",
            Vec::new(),
        )));
    }
    if head.len() == 2 && token_word(head.get(1)) == Some("cant_block") {
        return Ok(Some(static_operation(
            ordinal,
            "static_cant_block",
            Vec::new(),
        )));
    }
    if head.len() == 2 && token_word(head.get(1)) == Some("cant_be_blocked") {
        return Ok(Some(static_operation(
            ordinal,
            "static_cant_be_blocked",
            Vec::new(),
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("cant_be_blocked_by")
        && token_word(head.get(2)) == Some("subtype")
    {
        let subtype = token_word(head.get(3))
            .ok_or_else(|| invalid_at(&ability.span, "blocking subtype is required"))?;
        return Ok(Some(static_operation(
            ordinal,
            "static_cant_be_blocked_by_subtype",
            vec![subtype_value(subtype.to_owned())],
        )));
    }
    if head.len() >= 4
        && token_word(head.get(1)) == Some("cant_be_blocked_by")
        && token_word(head.get(2)) == Some("card_types")
    {
        let where_index = head[3..]
            .iter()
            .position(|token| token_word(Some(token)) == Some("where"))
            .map(|index| index + 3);
        let permanent_type_end = where_index.unwrap_or(head.len());
        let mut permanent_types = head[3..permanent_type_end]
            .iter()
            .map(|token| {
                token_word(Some(token))
                    .filter(|value| {
                        matches!(*value, "artifact" | "creature" | "enchantment" | "land")
                    })
                    .map(|value| card_type_value(value.to_owned()))
                    .ok_or_else(|| invalid_at(&ability.span, "blocking card type is unsupported"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if permanent_types.is_empty() {
            return Err(invalid_at(
                &ability.span,
                "blocking card types cannot be empty",
            ));
        }
        if let Some(where_index) = where_index {
            if head.len() != where_index + 2
                || token_word(head.get(where_index + 1)) != Some("attached_creature")
            {
                return Err(invalid_at(
                    &ability.span,
                    "blocking subject must be attached_creature",
                ));
            }
            permanent_types.push(super::rule_key_value("attached_creature"));
        }
        return Ok(Some(static_operation(
            ordinal,
            "static_cant_be_blocked_by_permanent_types",
            permanent_types,
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("landwalk")
        && token_word(head.get(2)) == Some("subtype")
    {
        let subtype = token_word(head.get(3))
            .ok_or_else(|| invalid_at(&ability.span, "landwalk subtype is required"))?;
        return Ok(Some(static_operation(
            ordinal,
            "static_landwalk_subtype",
            vec![subtype_value(subtype.to_owned())],
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("must_be_blocked_by_all_able")
        && token_word(head.get(2)) == Some("where")
        && token_word(head.get(3)) == Some("attached_creature")
    {
        return Ok(Some(static_operation(
            ordinal,
            "static_attached_must_be_blocked_by_all_able",
            Vec::new(),
        )));
    }
    if head.len() == 2 {
        let operation = match token_word(head.get(1)) {
            Some("can_block_any_number") => "static_can_block_any_number",
            Some("must_be_blocked_by_all_flying") => "static_must_be_blocked_by_all_flying",
            _ => "",
        };
        if !operation.is_empty() {
            return Ok(Some(static_operation(ordinal, operation, Vec::new())));
        }
    }
    if head.len() == 5
        && token_word(head.get(1)) == Some("can_attack_as_though_no_defender")
        && token_word(head.get(2)) == Some("where")
        && token_word(head.get(3)) == Some("attached_subtype")
    {
        let subtype = token_word(head.get(4))
            .ok_or_else(|| invalid_at(&ability.span, "attached subtype is required"))?;
        return Ok(Some(static_operation(
            ordinal,
            "static_attached_can_attack_as_though_no_defender",
            vec![subtype_value(subtype.to_owned())],
        )));
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("blockable_only_by")
        && token_word(head.get(2)) == Some("subtype")
        && token_word(head.get(4)) == Some("where")
        && token_word(head.get(5)) == Some("attached_creature")
    {
        let subtype = token_word(head.get(3))
            .ok_or_else(|| invalid_at(&ability.span, "blocking subtype is required"))?;
        return Ok(Some(static_operation(
            ordinal,
            "static_attached_blockable_only_by_subtype",
            vec![subtype_value(subtype.to_owned())],
        )));
    }
    if head.len() == 4 && token_word(head.get(1)) == Some("cant_block_color_power_at_least") {
        let color = color(token_word(head.get(2)), ability)?;
        let minimum_power = token_integer(head.get(3)).ok_or_else(|| {
            invalid_at(
                &ability.span,
                "static color blocking restriction requires an integer power threshold",
            )
        })?;
        return Ok(Some(static_operation(
            ordinal,
            "static_cant_block_color_power_at_least",
            vec![color_value(color), integer_value(minimum_power)],
        )));
    }
    let (operation_name, amount) = match token_word(head.get(1)) {
        Some("cant_block_power_at_least") if head.len() == 3 => {
            let minimum_power = token_integer(head.get(2)).ok_or_else(|| {
                invalid_at(
                    &ability.span,
                    "static blocking restriction requires an integer power threshold",
                )
            })?;
            ("static_cant_block_power_at_least", minimum_power)
        }
        Some("additional_block_capacity") if head.len() == 3 => {
            let additional = token_integer(head.get(2))
                .filter(|additional| *additional > 0 && u16::try_from(*additional).is_ok())
                .ok_or_else(|| {
                    invalid_at(
                        &ability.span,
                        "additional block capacity must be a positive 16-bit integer",
                    )
                })?;
            ("static_additional_block_capacity", additional)
        }
        _ => return Ok(None),
    };
    Ok(Some(static_operation(
        ordinal,
        operation_name,
        vec![integer_value(amount)],
    )))
}

fn static_operation(
    ordinal: usize,
    operation_name: &str,
    operands: Vec<proto::Value>,
) -> proto::AbilityDefinition {
    ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(operation_name, operands)],
    )
}
