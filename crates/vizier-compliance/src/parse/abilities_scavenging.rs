use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation, proto,
    rule_key_value, token_integer, token_word,
};

pub(super) fn parse_activated(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    if token_word(ability.head.get(1)) != Some("self_regenerate")
        || token_word(ability.head.get(2)) != Some("removing_source_counter")
    {
        return Ok(None);
    }
    if ability.children.is_some() {
        return Err(invalid_at(
            &ability.span,
            "counter-paid regeneration does not accept a mana or tap cost block",
        ));
    }
    let counter = token_word(ability.head.get(3));
    if ability.head.len() != 5
        || !matches!(counter, Some("corpse" | "vitality"))
        || token_integer(ability.head.get(4)) != Some(1)
    {
        return Err(invalid_at(
            &ability.span,
            "counter-paid regeneration requires one supported source counter",
        ));
    }
    let counter = counter.expect("validated counter kind");
    let mut definition = ability_definition(
        format!("activated_{ordinal}"),
        proto::AbilityKind::Activated,
        Vec::new(),
        vec![operation(
            "self_regenerate_removing_source_counter",
            vec![rule_key_value(counter), integer_value(1)],
        )],
    );
    definition.activation_mana_cost = Some(proto::ManaCost::default());
    Ok(Some(definition))
}

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    (head.len() == 5
        && token_word(head.get(1)) == Some("each_end_step")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("add_source_counters_for_creatures_died_this_turn")
        && token_word(head.get(4)) == Some("corpse"))
    .then(|| {
        ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "each_end_step_add_source_counters_for_creatures_died_this_turn",
                vec![rule_key_value("corpse")],
            )],
        )
    })
}
