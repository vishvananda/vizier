use super::{Statement, abilities, proto, token_word};

pub(super) fn parse(ability: &Statement, ordinal: usize) -> Option<proto::AbilityDefinition> {
    let head = &ability.head;
    (head.len() == 6
        && token_word(head.get(1)) == Some("attached_creature_dies")
        && token_word(head.get(2)) == Some("effect")
        && token_word(head.get(3)) == Some("deal_damage")
        && token_word(head.get(4)) == Some("subject_controller")
        && token_word(head.get(5)) == Some("subject_toughness"))
    .then(|| {
        abilities::ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![abilities::operation(
                "attached_creature_dies_damage_toughness",
                Vec::new(),
            )],
        )
    })
}
