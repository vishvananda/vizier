use super::{ComplianceError, Statement, invalid_at, operation, proto, rule_key_value, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 6
        || token_word(head.first()) != Some("trigger")
        || token_word(head.get(1)) != Some("source_enters")
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("fight")
    {
        return Ok(None);
    }
    let target = token_word(head.get(4))
        .filter(|value| {
            matches!(
                *value,
                "another_target_creature" | "opponent_target_creature"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "unsupported fight target"))?;
    let choice = token_word(head.get(5))
        .filter(|value| matches!(*value, "optional" | "mandatory"))
        .ok_or_else(|| invalid_at(&ability.span, "fight needs optional or mandatory"))?;
    Ok(Some(super::ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_entry_fight",
            vec![rule_key_value(target), rule_key_value(choice)],
        )],
    )))
}

pub(super) fn parse_spell(ability: &Statement) -> Option<proto::TypedOperation> {
    (ability.head.len() == 3
        && token_word(ability.head.first()) == Some("spell")
        && token_word(ability.head.get(1)) == Some("fight")
        && token_word(ability.head.get(2)) == Some("disjoint_target_creatures"))
    .then(|| operation("fight_disjoint_target_creatures", Vec::new()))
}
