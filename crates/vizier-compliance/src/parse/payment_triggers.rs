use super::abilities::{
    ability_definition, card_type_value, color_value, integer_value, mana_kind_value, operation,
    rule_key_value,
};
use super::{
    ComplianceError, Statement, assignment, children, color, invalid_at, parse_mana_cost, proto,
    token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if let Some(definition) = parse_spell_cast(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if let Some(definition) = parse_attack_payment(ability, ordinal)? {
        return Ok(Some(definition));
    }
    let head = &ability.head;
    let (permanent_type, amount_index) = if head.len() == 5
        && token_word(head.get(1)) == Some("creature_dies")
        && token_word(head.get(2)) == Some("source_controller")
        && token_word(head.get(3)) == Some("may_pay_gain_life")
    {
        ("creature", 4)
    } else if head.len() == 7
        && token_word(head.get(1)) == Some("permanent_dies")
        && token_word(head.get(2)) == Some("card_type")
        && token_word(head.get(4)) == Some("source_controller")
        && token_word(head.get(5)) == Some("may_pay_gain_life")
    {
        (
            token_word(head.get(3))
                .ok_or_else(|| invalid_at(&ability.span, "death payment card type is required"))?,
            6,
        )
    } else {
        return Ok(None);
    };
    let amount = token_integer(head.get(amount_index))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "life gain must be positive"))?;
    let [field] = children(ability)? else {
        return Err(invalid_at(
            &ability.span,
            "death payment trigger requires one mana_cost field",
        ));
    };
    let (name, values) = assignment(field)?;
    if name != "mana_cost" {
        return Err(invalid_at(
            &field.span,
            "death payment field must be mana_cost",
        ));
    }
    let cost = parse_mana_cost(values, field)?;
    if cost.requirements.is_empty() {
        return Err(invalid_at(
            &field.span,
            "death payment mana cost must be nonempty",
        ));
    }
    let mut operands = vec![
        card_type_value(permanent_type.to_owned()),
        integer_value(amount),
    ];
    for requirement in cost.requirements {
        if requirement.amount <= 0 || requirement.kind() == proto::ManaKind::Variable {
            return Err(invalid_at(
                &field.span,
                "death payment requires positive fixed mana components",
            ));
        }
        operands.push(mana_kind_value(requirement.kind()));
        operands.push(integer_value(requirement.amount));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "permanent_dies_controller_may_pay_gain_life",
            operands,
        )],
    )))
}

fn parse_attack_payment(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 5
        || token_word(head.get(1)) != Some("attacks")
        || token_word(head.get(2)) != Some("source_controller")
        || token_word(head.get(3)) != Some("pay_or_damage")
    {
        return Ok(None);
    }
    let amount = token_integer(head.get(4))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "unpaid damage must be positive"))?;
    let [field] = children(ability)? else {
        return Err(invalid_at(
            &ability.span,
            "attack payment trigger requires one mana_cost field",
        ));
    };
    let (name, values) = assignment(field)?;
    if name != "mana_cost" {
        return Err(invalid_at(
            &field.span,
            "attack payment field must be mana_cost",
        ));
    }
    let cost = parse_mana_cost(values, field)?;
    if cost.requirements.is_empty() {
        return Err(invalid_at(
            &field.span,
            "attack payment mana cost must be nonempty",
        ));
    }
    let mut operands = vec![integer_value(amount)];
    for requirement in cost.requirements {
        if requirement.amount <= 0 || requirement.kind() == proto::ManaKind::Variable {
            return Err(invalid_at(
                &field.span,
                "attack payment requires positive fixed mana components",
            ));
        }
        operands.push(mana_kind_value(requirement.kind()));
        operands.push(integer_value(requirement.amount));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_attacks_controller_pay_or_damage",
            operands,
        )],
    )))
}

fn parse_spell_cast(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if let Some(definition) = parse_spell_cast_source_counters(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if head.len() == 7
        && token_word(head.get(1)) == Some("spell_cast")
        && token_word(head.get(2)) == Some("card_type")
        && token_word(head.get(4)) == Some("source_controller")
        && token_word(head.get(5)) == Some("may_draw")
    {
        let card_type = token_word(head.get(3))
            .filter(|card_type| *card_type == "enchantment")
            .ok_or_else(|| invalid_at(&ability.span, "optional draw requires enchantment"))?;
        let count = token_integer(head.get(6))
            .filter(|count| *count > 0)
            .ok_or_else(|| invalid_at(&ability.span, "draw count must be positive"))?;
        if !ability.children.as_deref().unwrap_or_default().is_empty() {
            return Err(invalid_at(
                &ability.span,
                "optional draw trigger takes no fields",
            ));
        }
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "spell_cast_controller_may_draw",
                vec![card_type_value(card_type.to_owned()), integer_value(count)],
            )],
        )));
    }
    if head.len() != 7
        || token_word(head.get(1)) != Some("spell_cast")
        || token_word(head.get(4)) != Some("source_controller")
        || token_word(head.get(5)) != Some("may_pay_gain_life")
    {
        return Ok(None);
    }
    let spell_filter = spell_filter_value(ability)?;
    let amount = token_integer(head.get(6))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "life gain must be positive"))?;
    let [field] = children(ability)? else {
        return Err(invalid_at(
            &ability.span,
            "spell-cast payment trigger requires one mana_cost field",
        ));
    };
    let (name, values) = assignment(field)?;
    if name != "mana_cost" {
        return Err(invalid_at(
            &field.span,
            "spell-cast payment field must be mana_cost",
        ));
    }
    let cost = parse_mana_cost(values, field)?;
    if cost.requirements.is_empty() {
        return Err(invalid_at(
            &field.span,
            "spell-cast payment mana cost must be nonempty",
        ));
    }
    let mut operands = vec![spell_filter, integer_value(amount)];
    for requirement in cost.requirements {
        if requirement.amount <= 0 || requirement.kind() == proto::ManaKind::Variable {
            return Err(invalid_at(
                &field.span,
                "spell-cast payment requires positive fixed mana components",
            ));
        }
        operands.push(mana_kind_value(requirement.kind()));
        operands.push(integer_value(requirement.amount));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "spell_cast_controller_may_pay_gain_life",
            operands,
        )],
    )))
}

fn parse_spell_cast_source_counters(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 10
        || token_word(head.get(1)) != Some("spell_cast")
        || token_word(head.get(4)) != Some("controller")
        || token_word(head.get(6)) != Some("effect")
        || token_word(head.get(7)) != Some("add_source_counters")
    {
        return Ok(None);
    }
    let spell_filter = spell_filter_value(ability)?;
    let controller = token_word(head.get(5))
        .filter(|scope| {
            matches!(
                *scope,
                "any" | "source_controller" | "opponent_of_source_controller"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "unsupported spell-cast controller scope"))?;
    let counter = token_word(head.get(8))
        .filter(|counter| matches!(*counter, "plus_one_plus_one" | "plus_one_plus_zero"))
        .ok_or_else(|| invalid_at(&ability.span, "unsupported source counter kind"))?;
    let amount = token_integer(head.get(9))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "source counter amount must be positive"))?;
    if !ability.children.as_deref().unwrap_or_default().is_empty() {
        return Err(invalid_at(
            &ability.span,
            "spell-cast source-counter trigger takes no fields",
        ));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "spell_cast_change_source_counters",
            vec![
                spell_filter,
                rule_key_value(controller),
                rule_key_value(counter),
                integer_value(amount),
            ],
        )],
    )))
}

fn spell_filter_value(ability: &Statement) -> Result<proto::Value, ComplianceError> {
    let filter = token_word(ability.head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "spell-cast filter value is required"))?;
    match token_word(ability.head.get(2)) {
        Some("color") => Ok(color_value(color(Some(filter), ability)?)),
        Some("card_type") => Ok(card_type_value(filter.to_owned())),
        _ => Err(invalid_at(
            &ability.span,
            "spell-cast filter must be a color or card type",
        )),
    }
}
