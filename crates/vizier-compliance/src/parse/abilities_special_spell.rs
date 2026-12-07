use super::{
    ComplianceError, Statement, ability_definition, boolean_value, integer_value, invalid_at,
    mana_kind, mana_kind_value, operation, proto, rule_key_value, token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    match token_word(ability.head.get(1)) {
        Some("add_mana_for_each")
            if ability.head.len() == 4
                && token_word(ability.head.get(2)) == Some("creature_card_in_graveyard") =>
        {
            let kind = mana_kind(token_word(ability.head.get(3)), ability)?;
            Ok(Some(ability_definition(
                format!("spell_{ordinal}"),
                proto::AbilityKind::Spell,
                Vec::new(),
                vec![operation(
                    "add_mana_for_each",
                    vec![
                        rule_key_value("creature_card_in_graveyard"),
                        mana_kind_value(kind),
                    ],
                )],
            )))
        }
        Some("look_at_top_choose_one_reorder") if ability.head.len() == 3 => {
            let count = token_integer(ability.head.get(2))
                .filter(|count| *count > 0 && u16::try_from(*count).is_ok())
                .ok_or_else(|| invalid_at(&ability.span, "top-library count must be positive"))?;
            Ok(Some(ability_definition(
                format!("spell_{ordinal}"),
                proto::AbilityKind::Spell,
                Vec::new(),
                vec![operation(
                    "look_at_top_choose_one_reorder",
                    vec![integer_value(count)],
                )],
            )))
        }
        Some("set_all_room_doors") if ability.head.len() == 3 => {
            let unlock = match token_word(ability.head.get(2)) {
                Some("unlocked") => true,
                Some("locked") => false,
                _ => {
                    return Err(invalid_at(
                        &ability.span,
                        "Room door state must be locked or unlocked",
                    ));
                }
            };
            Ok(Some(super::spell_definition(
                ordinal,
                operation("set_all_room_doors", vec![boolean_value(unlock)]),
            )))
        }
        _ => Ok(None),
    }
}
