use super::{
    ComplianceError, Statement, ability_definition, card_type_value, invalid_at, keyword_value,
    operation, proto, rule_key_value, subtype_value, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(3)) != Some("grant_keyword") {
        return Ok(None);
    }
    let step = token_word(head.get(1))
        .filter(|value| matches!(*value, "upkeep" | "draw_step" | "beginning_of_combat"));
    if step.is_none() || token_word(head.get(2)) != Some("source_controller") {
        return Err(invalid_at(
            &ability.span,
            "triggered keyword grant requires a supported step and source_controller scope",
        ));
    }
    let keyword =
        token_word(head.get(4)).ok_or_else(|| invalid_at(&ability.span, "keyword is required"))?;
    let mut operands = vec![
        rule_key_value(step.expect("validated step")),
        rule_key_value("source_controller"),
        keyword_value(keyword.to_owned()),
    ];
    if head.len() == 13
        && token_word(head.get(5)) == Some("target")
        && token_word(head.get(6)) == Some("creature")
        && token_word(head.get(7)) == Some("excluding_subtype")
        && token_word(head.get(9)) == Some("controller")
        && token_word(head.get(11)) == Some("until_next")
        && token_word(head.get(12)) == Some("upkeep")
    {
        let subtype = token_word(head.get(8))
            .ok_or_else(|| invalid_at(&ability.span, "excluded subtype is required"))?;
        let controller = token_word(head.get(10))
            .filter(|value| matches!(*value, "any" | "source_controller" | "opponent"))
            .ok_or_else(|| invalid_at(&ability.span, "target controller relation is invalid"))?;
        operands.extend([
            rule_key_value("target"),
            card_type_value("creature".to_owned()),
            rule_key_value("excluding_subtype"),
            subtype_value(subtype.to_owned()),
            rule_key_value(controller),
            rule_key_value("next_upkeep"),
        ]);
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation("step_grant_keyword", operands)],
        )));
    }
    if token_word(head.get(5)) != Some("recipient") {
        return Err(invalid_at(
            &ability.span,
            "triggered keyword grant requires a typed recipient",
        ));
    }
    match token_word(head.get(6)) {
        Some("source") if head.len() == 9 && token_word(head.get(7)) == Some("duration") => {
            operands.push(rule_key_value("source"));
        }
        Some("target")
            if head.len() == 14
                && token_word(head.get(7)) == Some("creature")
                && token_word(head.get(8)) == Some("excluding_subtype")
                && token_word(head.get(10)) == Some("controller")
                && token_word(head.get(12)) == Some("duration") =>
        {
            let subtype = token_word(head.get(9))
                .ok_or_else(|| invalid_at(&ability.span, "excluded subtype is required"))?;
            let controller = token_word(head.get(11))
                .filter(|value| matches!(*value, "any" | "source_controller" | "opponent"))
                .ok_or_else(|| {
                    invalid_at(&ability.span, "target controller relation is invalid")
                })?;
            operands.extend([
                rule_key_value("target"),
                card_type_value("creature".to_owned()),
                rule_key_value("excluding_subtype"),
                subtype_value(subtype.to_owned()),
                rule_key_value(controller),
            ]);
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "triggered keyword grant requires a typed source or target recipient and duration",
            ));
        }
    }
    let duration = token_word(head.last())
        .filter(|value| matches!(*value, "end_of_turn" | "end_of_combat" | "next_upkeep"));
    let Some(duration) = duration else {
        return Err(invalid_at(
            &ability.span,
            "triggered keyword grant requires a supported typed duration",
        ));
    };
    operands.push(rule_key_value(duration));
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation("step_grant_keyword", operands)],
    )))
}
