use super::abilities::{ability_definition, color_value, integer_value, operation, subtype_value};
use super::{Statement, color, proto, token_integer, token_word};

pub(super) fn parse(ability: &Statement, ordinal: usize) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    if head.len() == 6
        && token_word(head.get(1)) == Some("land_tapped_for_mana")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("deal_damage")
        && token_word(head.get(4)) == Some("activating_player")
    {
        let amount = token_integer(head.get(5)).filter(|amount| *amount > 0)?;
        return Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "land_tapped_for_mana_damage_player",
                vec![integer_value(amount)],
            )],
        ));
    }
    if head.len() == 7
        && token_word(head.get(1)) == Some("land_tapped_for_mana")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("add_mana")
        && token_word(head.get(4)) == Some("activating_player")
        && token_word(head.get(5)) == Some("produced_kind")
    {
        let amount = token_integer(head.get(6)).filter(|amount| *amount > 0)?;
        return Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "land_tapped_for_mana_add_player_produced_kind",
                vec![integer_value(amount)],
            )],
        ));
    }
    if head.len() == 8
        && token_word(head.get(1)) == Some("land_subtype_tapped_for_mana")
        && token_word(head.get(3)) == Some("effect")
        && token_word(head.get(4)) == Some("add_mana")
        && token_word(head.get(5)) == Some("activating_player")
    {
        let subtype = token_word(head.get(2))?;
        let mana_color = color(token_word(head.get(6)), ability).ok()?;
        let amount = token_integer(head.get(7)).filter(|amount| *amount > 0)?;
        return Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "land_subtype_tapped_for_mana_add_player",
                vec![
                    subtype_value(subtype.to_owned()),
                    color_value(mana_color),
                    integer_value(amount),
                ],
            )],
        ));
    }
    if head.len() != 7
        || token_word(head.get(1)) != Some("attached_land_tapped_for_mana")
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("add_mana")
        || token_word(head.get(4)) != Some("activating_player")
    {
        return None;
    }
    let mana_color = color(token_word(head.get(5)), ability).ok()?;
    let amount = token_integer(head.get(6)).filter(|amount| *amount > 0)?;
    Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "attached_land_tapped_for_mana_add_player",
            vec![color_value(mana_color), integer_value(amount)],
        )],
    ))
}
