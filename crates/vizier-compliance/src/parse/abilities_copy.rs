use super::{
    AbilityResult, Statement, ability_definition, boolean_value, card_type_value, invalid_at,
    operation, proto, token_word,
};

pub(super) fn parse_static(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, crate::ComplianceError> {
    let head = &ability.head;
    if head.len() != 7 || token_word(head.get(1)) != Some("enters_as_copy") {
        return Ok(None);
    }
    if token_word(head.get(3)) != Some("copy_colors")
        || token_word(head.get(5)) != Some("retain_upkeep_recopy")
    {
        return Err(invalid_at(
            &ability.span,
            "enter-as-copy requires typed copy_colors and retain_upkeep_recopy flags",
        ));
    }
    let permanent_type = token_word(head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "enter-as-copy requires a permanent type"))?;
    if !matches!(
        permanent_type,
        "artifact" | "creature" | "enchantment" | "land"
    ) {
        return Err(invalid_at(
            &ability.span,
            "enter-as-copy requires a supported permanent type",
        ));
    }
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation(
            "enters_as_copy",
            vec![
                card_type_value(permanent_type.to_owned()),
                boolean_value(flag(ability, 4, "copy_colors")?),
                boolean_value(flag(ability, 6, "retain_upkeep_recopy")?),
            ],
        )],
    )))
}

pub(super) fn parse_trigger(ability: &Statement, ordinal: usize) -> AbilityResult {
    let head = &ability.head;
    if head.len() != 4
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("source_controller")
        || token_word(head.get(3)) != Some("become_copy_target_creature")
    {
        return Err(invalid_at(
            &ability.span,
            "unsupported local copy trigger definition",
        ));
    }
    Ok(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_source_controller_become_copy_target_creature",
            Vec::new(),
        )],
    ))
}

fn flag(ability: &Statement, index: usize, name: &str) -> Result<bool, crate::ComplianceError> {
    match token_word(ability.head.get(index)) {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err(invalid_at(
            &ability.span,
            format!("enter-as-copy {name} flag must be true or false"),
        )),
    }
}
