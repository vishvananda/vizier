//! Admission for the two typed faces of an adventurer card.

use crate::source::NormalizedCard;

pub(super) fn validate(card: &NormalizedCard) -> Result<(), &'static str> {
    let [main, adventure] = card.faces.as_slice() else {
        return Err("adventure layout requires a main face and one Adventure face");
    };
    if main.type_line.card_types.iter().any(|kind| kind == "Land") {
        return Err(
            "the engine offers an adventurer card as two casts and does not play a land main face (rule 715.3)",
        );
    }
    if main
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Instant" || kind == "Sorcery")
        || !main.type_line.card_types.iter().any(|kind| {
            matches!(
                kind.as_str(),
                "Artifact" | "Battle" | "Creature" | "Enchantment" | "Planeswalker"
            )
        })
    {
        return Err("adventure main face must be a permanent spell");
    }
    if adventure
        .type_line
        .subtypes
        .iter()
        .any(|kind| kind == "Omen")
    {
        return Err(
            "the engine does not shuffle a resolved Omen spell into its owner's library (rule 720.3d)",
        );
    }
    if !adventure
        .type_line
        .subtypes
        .iter()
        .any(|kind| kind == "Adventure")
        || adventure.type_line.card_types.len() != 1
        || !matches!(
            adventure.type_line.card_types[0].as_str(),
            "Instant" | "Sorcery"
        )
    {
        return Err("adventure face must be an instant or sorcery with Adventure subtype");
    }
    if adventure.oracle_text.trim().is_empty() {
        return Err("adventure face needs spell text");
    }
    Ok(())
}
