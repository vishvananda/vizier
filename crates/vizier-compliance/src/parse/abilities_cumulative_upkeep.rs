use super::{
    ComplianceError, Statement, ability_definition, children, integer_value, invalid_at,
    mana_kind_value, operation, parse_mana_cost, proto, rule_key_value, token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.first()) != Some("trigger")
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("source_controller")
    {
        return Ok(None);
    }
    let (key, operands) = match token_word(head.get(3)) {
        Some("cumulative_upkeep_mana") if head.len() == 4 => {
            let [field] = children(ability)? else {
                return Err(invalid_at(
                    &ability.span,
                    "cumulative mana upkeep needs mana_cost",
                ));
            };
            let (name, values) = super::assignment(field)?;
            if name != "mana_cost" {
                return Err(invalid_at(
                    &field.span,
                    "cumulative mana upkeep needs mana_cost",
                ));
            }
            let mut operands = Vec::new();
            for requirement in parse_mana_cost(values, field)?.requirements {
                if requirement.amount <= 0 || requirement.kind() == proto::ManaKind::Variable {
                    return Err(invalid_at(
                        &field.span,
                        "cumulative mana cost must be fixed",
                    ));
                }
                operands.push(mana_kind_value(requirement.kind()));
                operands.push(integer_value(requirement.amount));
            }
            if operands.is_empty() {
                return Err(invalid_at(
                    &field.span,
                    "cumulative mana cost must be nonempty",
                ));
            }
            ("local_cumulative_upkeep_mana", operands)
        }
        Some("cumulative_upkeep_life") if head.len() == 5 => {
            let amount = token_integer(head.get(4))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "positive life cost required"))?;
            ("local_cumulative_upkeep_life", vec![integer_value(amount)])
        }
        Some("cumulative_upkeep_counter") if head.len() == 6 => {
            let kind = token_word(head.get(4))
                .ok_or_else(|| invalid_at(&ability.span, "counter kind required"))?;
            let amount = token_integer(head.get(5))
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid_at(&ability.span, "positive counter amount required"))?;
            (
                "local_cumulative_upkeep_counter",
                vec![rule_key_value(kind), integer_value(amount)],
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(key, operands)],
    )))
}
