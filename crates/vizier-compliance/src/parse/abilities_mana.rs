use super::{
    ComplianceError, Statement, ability_definition, assignment, boolean, integer_value, invalid_at,
    mana_kind, mana_kind_value, operation, parse_activation_source_disposition, parse_mana_cost,
    proto, rule_key_value, token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.first()) != Some("mana") || token_word(head.get(1)) != Some("add") {
        return Ok(None);
    }
    let kind = token_word(head.get(2));
    let choice = head.len() == 5 && token_word(head.get(3)) == Some("or");
    let kind_value = if kind == Some("any_color") {
        rule_key_value("any_color")
    } else {
        mana_kind_value(mana_kind(kind, ability)?)
    };
    let amount = match head.len() {
        5 if choice => 1,
        3 => 1,
        4 => token_integer(head.get(3))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&ability.span, "mana amount must be positive"))?,
        _ => {
            return Err(invalid_at(
                &ability.span,
                "unsupported local mana ability definition",
            ));
        }
    };
    let mut definition = ability_definition(
        format!("mana_{ordinal}"),
        proto::AbilityKind::Mana,
        Vec::new(),
        vec![operation(
            "add_mana",
            vec![kind_value, integer_value(amount)],
        )],
    );
    if choice {
        let first = mana_kind(kind, ability)?;
        let second = mana_kind(token_word(head.get(4)), ability)?;
        if first == second {
            return Err(invalid_at(&ability.span, "mana choices must be distinct"));
        }
        definition.operations = vec![operation(
            "add_mana_choice",
            vec![mana_kind_value(first), mana_kind_value(second)],
        )];
    }
    let fields = ability.children.as_deref().unwrap_or_default();
    if fields.is_empty() {
        definition.taps_source = true;
        return Ok(Some(definition));
    }
    let mut saw_controller_damage = false;
    let mut saw_mana_cost = false;
    let mut saw_taps_source = false;
    let mut saw_sacrifices_source = false;
    let mut saw_source_disposition = false;
    for field in fields {
        let (name, values) = assignment(field)?;
        match name {
            "controller_damage" if !saw_controller_damage => {
                let [amount] = values else {
                    return Err(invalid_at(
                        &field.span,
                        "controller damage needs one amount",
                    ));
                };
                let amount = token_integer(Some(amount))
                    .filter(|amount| *amount > 0)
                    .ok_or_else(|| invalid_at(&field.span, "controller damage must be positive"))?;
                definition.operations.push(operation(
                    "mana_controller_damage",
                    vec![integer_value(amount)],
                ));
                saw_controller_damage = true;
            }
            "mana_cost" if !saw_mana_cost => {
                definition.activation_mana_cost = Some(parse_mana_cost(values, field)?);
                saw_mana_cost = true;
            }
            "taps_source" if !saw_taps_source => {
                definition.taps_source = boolean(values, field)?;
                saw_taps_source = true;
            }
            "sacrifices_source" if !saw_sacrifices_source => {
                if saw_source_disposition {
                    return Err(invalid_at(
                        &field.span,
                        "use either sacrifices_source or source_disposition, not both",
                    ));
                }
                definition.sacrifices_source = boolean(values, field)?;
                saw_sacrifices_source = true;
            }
            "source_disposition" if !saw_source_disposition => {
                if saw_sacrifices_source {
                    return Err(invalid_at(
                        &field.span,
                        "use either sacrifices_source or source_disposition, not both",
                    ));
                }
                definition.source_disposition =
                    parse_activation_source_disposition(values, field)?.into();
                saw_source_disposition = true;
            }
            "spend_restriction" => {
                let [predicate, card_type] = values else {
                    return Err(invalid_at(
                        &field.span,
                        "mana spend restriction requires a predicate and card type",
                    ));
                };
                let predicate = token_word(Some(predicate));
                let card_type = token_word(Some(card_type));
                if predicate != Some("cast_spell")
                    || !matches!(
                        card_type,
                        Some("artifact" | "creature" | "enchantment" | "land")
                    )
                {
                    return Err(invalid_at(
                        &field.span,
                        "mana spend restriction must be cast_spell and a portable card type",
                    ));
                }
                definition
                    .mana_spend_restrictions
                    .push(proto::ManaSpendRestriction {
                        predicate_key: "cast_spell".to_owned(),
                        card_type_key: card_type.expect("validated card type").to_owned(),
                    });
            }
            _ => {
                return Err(invalid_at(
                    &field.span,
                    "duplicate or unknown mana-ability field",
                ));
            }
        }
    }
    if !definition.taps_source
        && !definition.sacrifices_source
        && definition.source_disposition == proto::ActivationSourceDisposition::Unspecified as i32
        && definition
            .activation_mana_cost
            .as_ref()
            .is_none_or(|cost| cost.requirements.is_empty())
    {
        return Err(invalid_at(
            &ability.span,
            "mana ability requires a mana, tap, or sacrifice cost",
        ));
    }
    Ok(Some(definition))
}
