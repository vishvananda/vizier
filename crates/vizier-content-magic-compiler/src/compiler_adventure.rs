//! Admission for the two typed faces of an adventurer or omen card.

use crate::source::NormalizedCard;

pub(super) fn validate(card: &NormalizedCard) -> Result<(), &'static str> {
    let [main, adventure] = card.faces.as_slice() else {
        return Err("adventure layout requires a main face and one Adventure face");
    };
    if main
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Instant" || kind == "Sorcery")
        || !main.type_line.card_types.iter().any(|kind| {
            matches!(
                kind.as_str(),
                "Artifact" | "Battle" | "Creature" | "Enchantment" | "Land" | "Planeswalker"
            )
        })
    {
        return Err("adventure main face must be a permanent card");
    }
    if !adventure
        .type_line
        .subtypes
        .iter()
        .any(|kind| kind == "Adventure" || kind == "Omen")
        || adventure.type_line.card_types.len() != 1
        || !matches!(
            adventure.type_line.card_types[0].as_str(),
            "Instant" | "Sorcery"
        )
    {
        return Err("adventure face must be an instant or sorcery with Adventure or Omen subtype");
    }
    if adventure.oracle_text.trim().is_empty() {
        return Err("adventure face needs spell text");
    }
    Ok(())
}
