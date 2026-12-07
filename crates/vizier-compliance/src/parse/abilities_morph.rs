use super::{
    ComplianceError, Statement, ability_definition, assignment, children, invalid_at,
    parse_mana_cost, proto, token_word,
};

pub(super) fn matches(ability: &Statement) -> bool {
    token_word(ability.head.first()) == Some("morph")
        || (token_word(ability.head.first()) == Some("activated")
            && token_word(ability.head.get(1)) == Some("morph"))
}

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<proto::AbilityDefinition, ComplianceError> {
    let cost = if token_word(ability.head.first()) == Some("activated") {
        if ability.head.len() != 2 {
            return Err(invalid_at(
                &ability.span,
                "activated morph requires a mana_cost field",
            ));
        }
        let fields = children(ability)?;
        if fields.len() != 1 {
            return Err(invalid_at(
                &ability.span,
                "activated morph requires one mana_cost field",
            ));
        }
        let (name, values) = assignment(&fields[0])?;
        if name != "mana_cost" {
            return Err(invalid_at(
                &ability.span,
                "activated morph requires mana_cost",
            ));
        }
        parse_mana_cost(values, &fields[0])?
    } else {
        if token_word(ability.head.first()) != Some("morph")
            || ability.head.len() < 2
            || ability.children.is_some()
        {
            return Err(invalid_at(&ability.span, "morph requires a mana cost list"));
        }
        parse_mana_cost(&ability.head[1..], ability)?
    };
    let mut definition = ability_definition(
        format!("morph_{ordinal}"),
        proto::AbilityKind::Activated,
        vec!["morph".to_owned()],
        Vec::new(),
    );
    definition.activation_mana_cost = Some(cost);
    Ok(definition)
}
