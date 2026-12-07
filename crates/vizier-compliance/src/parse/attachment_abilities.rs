use super::abilities::{
    ability_definition, boolean_value, integer_value, keyword_value, mana_kind_value, operation,
};
use super::{
    ComplianceError, Statement, assignment, children, invalid_at, parse_mana_cost, proto,
    token_word,
};

pub(super) fn parse_attachment_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if let Some(definition) = parse_source_entry_keyword_trigger(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("attached_permanent_becomes_tapped")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("deal_damage")
        && token_word(head.get(4)) == Some("attached_controller")
    {
        let amount = super::token_integer(head.get(5))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "trigger damage amount must be positive"))?;
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "attached_permanent_tapped_damage_controller",
                vec![integer_value(amount)],
            )],
        )));
    }
    if head.len() == 6
        && token_word(head.get(1)) == Some("source_enters")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("set_tapped")
        && token_word(head.get(4)) == Some("attached")
    {
        let tapped = match token_word(head.get(5)) {
            Some("true") => true,
            Some("false") => false,
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "attached tapped state must be true or false",
                ));
            }
        };
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "source_enters_set_attached_tapped",
                vec![boolean_value(tapped)],
            )],
        )));
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(2)) == Some("source_controller")
        && token_word(head.get(3)) == Some("may_pay_to_untap_source")
    {
        return upkeep_payment_definition(
            ability,
            ordinal,
            "upkeep_controller_may_pay_untap_source",
            Vec::new(),
        )
        .map(Some);
    }
    if head.len() == 4
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(2)) == Some("source_controller")
        && token_word(head.get(3)) == Some("pay_or_sacrifice_source")
    {
        return upkeep_payment_definition(
            ability,
            ordinal,
            "upkeep_controller_pay_or_sacrifice_source",
            Vec::new(),
        )
        .map(Some);
    }
    if head.len() == 5
        && token_word(head.get(1)) == Some("upkeep")
        && token_word(head.get(2)) == Some("source_controller")
        && token_word(head.get(3)) == Some("pay_or_damage")
    {
        let amount = super::token_integer(head.get(4))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "unpaid damage must be positive"))?;
        return upkeep_payment_definition(
            ability,
            ordinal,
            "upkeep_controller_pay_or_damage",
            vec![integer_value(amount)],
        )
        .map(Some);
    }
    if head.len() != 4
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("attached_controller")
        || token_word(head.get(3)) != Some("may_pay_to_untap")
    {
        if head.len() == 5
            && token_word(head.get(1)) == Some("upkeep")
            && token_word(head.get(2)) == Some("source_controller")
            && token_word(head.get(3)) == Some("sacrifice_another_creature_or_damage")
        {
            let amount = super::token_integer(head.get(4))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "fallback damage must be positive"))?;
            return Ok(Some(ability_definition(
                format!("trigger_{ordinal}"),
                proto::AbilityKind::Triggered,
                Vec::new(),
                vec![operation(
                    "upkeep_controller_sacrifice_another_creature_or_damage",
                    vec![integer_value(amount)],
                )],
            )));
        }
        if head.len() == 5
            && token_word(head.get(1)) == Some("upkeep")
            && token_word(head.get(2)) == Some("attached_controller")
            && token_word(head.get(3)) == Some("may_pay_any_to_prevent_damage")
        {
            let amount = super::token_integer(head.get(4))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| {
                    invalid_at(&ability.span, "prevented damage amount must be positive")
                })?;
            return Ok(Some(ability_definition(
                format!("trigger_{ordinal}"),
                proto::AbilityKind::Triggered,
                Vec::new(),
                vec![operation(
                    "upkeep_attached_controller_any_mana_prevent_damage",
                    vec![integer_value(amount)],
                )],
            )));
        }
        if head.len() == 5
            && token_word(head.get(1)) == Some("upkeep")
            && token_word(head.get(2)) == Some("attached_controller")
            && token_word(head.get(3)) == Some("may_pay_gain_life")
        {
            let amount = super::token_integer(head.get(4))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "life gain must be positive"))?;
            return upkeep_payment_definition(
                ability,
                ordinal,
                "upkeep_attached_controller_may_pay_gain_life",
                vec![integer_value(amount)],
            )
            .map(Some);
        }
        return Ok(None);
    }
    let [field] = children(ability)? else {
        return Err(invalid_at(
            &ability.span,
            "pay-to-untap trigger requires one mana_cost field",
        ));
    };
    let (name, values) = assignment(field)?;
    if name != "mana_cost" {
        return Err(invalid_at(
            &field.span,
            "pay-to-untap field must be mana_cost",
        ));
    }
    let cost = parse_mana_cost(values, field)?;
    let [requirement] = cost.requirements.as_slice() else {
        return Err(invalid_at(
            &field.span,
            "pay-to-untap currently requires one generic mana component",
        ));
    };
    if requirement.kind() != proto::ManaKind::Generic || requirement.amount <= 0 {
        return Err(invalid_at(
            &field.span,
            "pay-to-untap currently requires a positive generic mana cost",
        ));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_attached_controller_may_pay_untap",
            vec![integer_value(requirement.amount)],
        )],
    )))
}

fn parse_source_entry_keyword_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 14
        || token_word(head.get(1)) != Some("source_enters")
        || token_word(head.get(2)) != Some("intervening")
        || token_word(head.get(3)) != Some("attached_has_keyword")
        || token_word(head.get(5)) != Some("effect")
        || token_word(head.get(6)) != Some("deal_damage")
        || token_word(head.get(7)) != Some("attached")
        || token_word(head.get(9)) != Some("and")
        || token_word(head.get(10)) != Some("remove_keyword")
        || token_word(head.get(11)) != Some("attached")
        || token_word(head.get(13)) != Some("while_source")
    {
        return Ok(None);
    }
    let condition_keyword = token_word(head.get(4));
    let removed_keyword = token_word(head.get(12));
    if condition_keyword != removed_keyword {
        return Err(invalid_at(
            &ability.span,
            "entry condition and removed keyword must match",
        ));
    }
    let keyword = condition_keyword
        .filter(|keyword| *keyword == "flying")
        .ok_or_else(|| invalid_at(&ability.span, "unsupported attached keyword removal"))?;
    let amount = super::token_integer(head.get(8))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "trigger damage amount must be positive"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_enters_attached_keyword_damage_and_removal",
            vec![keyword_value(keyword.to_owned()), integer_value(amount)],
        )],
    )))
}

fn upkeep_payment_definition(
    ability: &Statement,
    ordinal: usize,
    operation_key: &str,
    mut operands: Vec<proto::Value>,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let [field] = children(ability)? else {
        return Err(invalid_at(
            &ability.span,
            "upkeep payment trigger requires one mana_cost field",
        ));
    };
    let (name, values) = assignment(field)?;
    if name != "mana_cost" {
        return Err(invalid_at(
            &field.span,
            "upkeep payment field must be mana_cost",
        ));
    }
    let cost = parse_mana_cost(values, field)?;
    if cost.requirements.is_empty() {
        return Err(invalid_at(
            &field.span,
            "upkeep payment mana cost must be nonempty",
        ));
    }
    for requirement in cost.requirements {
        if requirement.amount <= 0 || requirement.kind() == proto::ManaKind::Variable {
            return Err(invalid_at(
                &field.span,
                "upkeep payment requires positive fixed mana components",
            ));
        }
        operands.push(mana_kind_value(requirement.kind()));
        operands.push(integer_value(requirement.amount));
    }
    Ok(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(operation_key, operands)],
    ))
}
