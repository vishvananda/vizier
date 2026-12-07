use super::{
    ComplianceError, Statement, ability_definition, card_type_value, integer_value, invalid_at,
    operation, proto, rule_key_value, token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if let Some(definition) = scry(ability, ordinal)? {
        return Ok(Some(definition));
    }
    if token_word(ability.head.get(1)) == Some("source_enters")
        && token_word(ability.head.get(2)) == Some("explore")
    {
        if ability.head.len() != 3 || ability.children.is_some() {
            return Err(invalid_at(&ability.span, "entry explore takes no operands"));
        }
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation("source_enters_explore", Vec::new())],
        )));
    }
    gain_life(ability, ordinal)
}

/// Generic case syntax for a source-only battlefield entry and fixed life gain.
fn gain_life(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("source_enters")
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("gain_life")
    {
        return Ok(None);
    }
    if head.len() != 6
        || token_word(head.first()) != Some("trigger")
        || !matches!(
            token_word(head.get(4)),
            Some("ability_controller" | "source_controller")
        )
    {
        return Err(invalid_at(
            &ability.span,
            "source-entry life trigger requires a fixed gain for its controller",
        ));
    }
    let amount = token_integer(head.get(5))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "source-entry life gain must be positive"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "zone_change_trigger",
            vec![
                rule_key_value("any"),
                rule_key_value("battlefield"),
                card_type_value("any".to_owned()),
                rule_key_value("any"),
                super::boolean_value(false),
                rule_key_value("any"),
                rule_key_value("gain_life"),
                rule_key_value("ability_controller"),
                integer_value(amount),
                rule_key_value("source"),
            ],
        )],
    )))
}

fn scry(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("source_enters") || token_word(head.get(2)) != Some("scry") {
        return Ok(None);
    }
    let count = token_integer(head.get(3))
        .filter(|count| {
            (1..=i64::from(vizier_content_magic::MAXIMUM_BOUNDED_ITEMS)).contains(count)
        })
        .filter(|_| head.len() == 4)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                "entry scry requires one bounded positive count",
            )
        })?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation("source_enters_scry", vec![integer_value(count)])],
    )))
}
